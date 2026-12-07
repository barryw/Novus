//===-- M68kCollapseMOVEMPass.cpp - Expand MOVEM pass -----------*- C++ -*-===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//
///
/// \file
/// `MOVEM` is an instruction that moves multiple registers a time according to
/// the given mask. Thus sometimes it's pretty expensive.
/// This file contains a pass that collapses sequential MOVEM instructions into
/// a single one.
///
//===----------------------------------------------------------------------===//

#include "M68k.h"
#include "M68kFrameLowering.h"
#include "M68kInstrInfo.h"
#include "M68kMachineFunction.h"
#include "M68kSubtarget.h"

#include "llvm/CodeGen/MachineFunctionPass.h"
#include "llvm/CodeGen/MachineInstrBuilder.h"
#include "llvm/CodeGen/MachineRegisterInfo.h"
#include "llvm/IR/EHPersonalities.h"
#include "llvm/IR/GlobalValue.h"
#include "llvm/Support/MathExtras.h"

using namespace llvm;

#define DEBUG_TYPE "m68k-collapse-movem"
#define PASS_NAME "M68k MOVEM collapser pass"

namespace {


enum UpdateType { Ascending, Descending, Intermixed };

/// An abtraction of the MOVEM chain currently processing
class MOVEMState {
  MachineBasicBlock::iterator Begin;
  MachineBasicBlock::iterator End;

  unsigned Base;

  int Start;
  int Stop;

  unsigned Mask;

  enum class AccessTy { None, Load, Store };
  AccessTy Access;

public:
  MOVEMState()
      : Begin(nullptr), End(nullptr), Base(0), Start(INT_MIN), Stop(INT_MAX),
        Mask(0), Access(AccessTy::None) {}

  void setBegin(MachineBasicBlock::iterator &MI) {
    assert(Begin == nullptr);
    Begin = MI;
  }

  void setEnd(MachineBasicBlock::iterator &MI) {
    assert(End == nullptr);
    End = MI;
  }

  bool hasBase() const { return Base != 0; }

  unsigned getBase() const {
    assert(Base);
    return Base;
  }

  MachineBasicBlock::iterator begin() {
    assert(Begin != nullptr);
    return Begin;
  }

  MachineBasicBlock::iterator end() {
    assert(End != nullptr);
    return End;
  }

  unsigned getMask() const { return Mask; }

  void setBase(int Value) {
    assert(!hasBase());
    Base = Value;
  }

  // You need to call this before Mask update
  UpdateType classifyUpdateByMask(unsigned NewMask) const {
    assert(NewMask && "Mask needs to select at least one register");

    // Compare extreme bits, not the aggregate mask: a later register can
    // otherwise be placed before an earlier one in memory.
    if ((NewMask & -NewMask) > Mask) {
      return Ascending;
    } else if (NewMask < (Mask & -Mask)) {
      return Descending;
    }

    return Intermixed;
  }

  bool update(int O, int M) {
    if (Mask & M)
      // We've already seen this register and are planning on collapsing it
      // into a MOVEM. This cannot be done twice for the same register in the
      // same MOVEM, so bail out now.
      return false;
    UpdateType Type = classifyUpdateByMask(M);
    if (Type == Intermixed)
      return false;
    if (Start == INT_MIN) {
      Start = Stop = O;
      updateMask(M);
      return true;
    } else if (Type == Descending && O == Start - 4) {
      Start -= 4;
      updateMask(M);
      return true;
    } else if (Type == Ascending && O == Stop + 4) {
      Stop += 4;
      updateMask(M);
      return true;
    }

    return false;
  }

  int getFinalOffset() const {
    assert(
        Start != INT_MIN &&
        "MOVEM in control mode should increment the address in each iteration");
    return Start;
  }

  bool updateMask(unsigned Value) {
    assert(isUInt<16>(Value) && "Mask must fit 16 bit");
    assert(!(Value & Mask) &&
           "This is weird, there should be no intersections");
    Mask |= Value;
    return true;
  }

  void setLoad() { Access = AccessTy::Load; }
  void setStore() { Access = AccessTy::Store; }

  bool isLoad() const { return Access == AccessTy::Load; }
  bool isStore() const { return Access == AccessTy::Store; }
};

/// This Pass first walks through all the MOVEM instructions
/// that are chained together and record each of the
/// instruction's properties like register mask and data
/// access type into a `MOVEState` instance.
/// Then we perform reduction / collapsing on this `MOVEMState`
/// representation before creating a new `MOVEM` instruction
/// based on the collapsed result, as well as removing
/// redundant `MOVEM` instructions.
class M68kCollapseMOVEM : public MachineFunctionPass {
public:
  static char ID;

  const M68kSubtarget *STI;
  const M68kInstrInfo *TII;
  const M68kRegisterInfo *TRI;
  const M68kMachineFunctionInfo *MFI;
  const M68kFrameLowering *FL;

  M68kCollapseMOVEM() : MachineFunctionPass(ID) {}

  void Finish(MachineBasicBlock &MBB, MOVEMState &State) {
    auto MI = State.begin();
    auto End = State.end();
    DebugLoc DL = MI->getDebugLoc();

    // No need to delete then add a single instruction
    if (std::next(MI) == End) {
      State = MOVEMState();
      return;
    }

    // Delete all the MOVEM instruction till the end. Their implicit operands
    // name the registers moved; the unified instruction must keep them, or
    // later passes see those registers as neither read nor written here.
    SmallVector<MachineOperand, 8> Registers;
    while (MI != End) {
      auto Next = std::next(MI);
      for (const MachineOperand &MO : MI->implicit_operands())
        if (MO.isReg())
          Registers.push_back(MO);
      MBB.erase(MI);
      MI = Next;
    }

    // Add a unified one
    MachineInstrBuilder Unified;
    if (State.isLoad()) {
      Unified = BuildMI(MBB, End, DL, TII->get(M68k::MOVM32mp))
                    .addImm(State.getMask())
                    .addImm(State.getFinalOffset())
                    .addReg(State.getBase());
    } else {
      Unified = BuildMI(MBB, End, DL, TII->get(M68k::MOVM32pm))
                    .addImm(State.getFinalOffset())
                    .addReg(State.getBase())
                    .addImm(State.getMask());
    }
    for (const MachineOperand &MO : Registers)
      Unified.add(MO);

    State = MOVEMState();
  }

  /// A long loaded into a register only to be stored by the next instruction
  /// is one memory-to-memory MOVE. Register allocation leaves many of these:
  /// a reloaded spill or a large constant on its way to an argument slot.
  /// MOVE sets the flags from the value either way.
  bool foldLoadIntoStore(MachineBasicBlock &MBB) {
    if (M68k::tuningOff(M68k::TuneLoadStoreFold))
      return false;
    // Addressing mode of a source or destination: (An), (d16,An),
    // (d8,An,Xn), or an immediate. -1 for anything else.
    auto LoadMode = [](unsigned Opcode) {
      switch (Opcode) {
      case M68k::MOV32rj:
      case M68k::MOV32aj:
        return 0;
      case M68k::MOV32rp:
      case M68k::MOV32ap:
        return 1;
      case M68k::MOV32rf:
      case M68k::MOV32af:
        return 2;
      case M68k::MOV32ri:
      case M68k::MOV32ai:
        return 3;
      }
      return -1;
    };
    auto StoreMode = [](unsigned Opcode) {
      switch (Opcode) {
      case M68k::MOV32jr:
      case M68k::MOV32ja:
        return 0;
      case M68k::MOV32pr:
      case M68k::MOV32pa:
        return 1;
      case M68k::MOV32fr:
      case M68k::MOV32fa:
        return 2;
      }
      return -1;
    };
    static const unsigned Folded[3][4] = {
        {M68k::MOV32jj, M68k::MOV32jp, M68k::MOV32jf, M68k::MOV32ji},
        {M68k::MOV32pj, M68k::MOV32pp, M68k::MOV32pf, M68k::MOV32pi},
        {M68k::MOV32fj, M68k::MOV32fp, M68k::MOV32ff, M68k::MOV32fi}};

    bool Modified = false;
    // Folding erases the instruction after the current one as well.
    for (auto I = MBB.begin(); I != MBB.end();) {
      MachineInstr &Load = *I++;
      int Source = LoadMode(Load.getOpcode());
      if (Source < 0)
        continue;
      auto Next = next_nodbg(MachineBasicBlock::iterator(Load), MBB.end());
      if (Next == MBB.end())
        continue;
      MachineInstr &Store = *Next;
      int Destination = StoreMode(Store.getOpcode());
      if (Destination < 0)
        continue;
      Register Reg = Load.getOperand(0).getReg();
      unsigned StoreOperands = Store.getNumExplicitOperands();
      const MachineOperand &Stored = Store.getOperand(StoreOperands - 1);
      if (!Stored.isReg() || Stored.getReg() != Reg)
        continue;
      // The destination address must not need the register, and nothing
      // later may read it.
      bool AddressUsesReg = false;
      for (unsigned I = 0; I != StoreOperands - 1; ++I) {
        const MachineOperand &MO = Store.getOperand(I);
        AddressUsesReg |= MO.isReg() && MO.getReg().isValid() &&
                          TRI->regsOverlap(MO.getReg(), Reg);
      }
      if (AddressUsesReg ||
          MBB.computeRegisterLiveness(
              TRI, Reg, std::next(MachineBasicBlock::const_iterator(Store)),
              32) != MachineBasicBlock::LQR_Dead)
        continue;

      MachineInstrBuilder New = BuildMI(MBB, Store, Store.getDebugLoc(),
                                        TII->get(Folded[Destination][Source]));
      for (unsigned I = 0; I != StoreOperands - 1; ++I)
        New.add(Store.getOperand(I));
      for (unsigned I = 1, E = Load.getNumExplicitOperands(); I != E; ++I)
        New.add(Load.getOperand(I));
      if (Store.registerDefIsDead(M68k::CCR, /*TRI=*/nullptr))
        New->findRegisterDefOperand(M68k::CCR, /*TRI=*/nullptr)->setIsDead();
      New.cloneMergedMemRefs({&Load, &Store});
      I = std::next(MachineBasicBlock::iterator(Store));
      Load.eraseFromParent();
      Store.eraseFromParent();
      Modified = true;
    }
    return Modified;
  }

  /// CMPI.L #1..8 with a register that dies there is SUBQ: the same
  /// subtraction and flags in two bytes instead of six.
  bool shrinkCompare(MachineBasicBlock &MBB) {
    bool Modified = false;
    for (MachineInstr &MI : make_early_inc_range(MBB)) {
      if (MI.getOpcode() != M68k::CMP32di || !MI.getOperand(0).isImm())
        continue;
      int64_t Imm = MI.getOperand(0).getImm();
      Register Reg = MI.getOperand(1).getReg();
      if (Imm < 1 || Imm > 8 ||
          MBB.computeRegisterLiveness(
              TRI, Reg, std::next(MachineBasicBlock::const_iterator(MI)), 32) !=
              MachineBasicBlock::LQR_Dead)
        continue;
      BuildMI(MBB, MI, MI.getDebugLoc(), TII->get(M68k::SUBQ32ri), Reg)
          .addReg(Reg, RegState::Kill)
          .addImm(Imm)
          ->findRegisterDefOperand(Reg, /*TRI=*/nullptr)
          ->setIsDead();
      MI.eraseFromParent();
      Modified = true;
    }
    return Modified;
  }

  /// MOVE and the logical operations already set N and Z from their result
  /// and clear V and C, exactly as TST would. Remove a TST of a data register
  /// when the instruction that last wrote the register was one of those and
  /// nothing between them changed the condition codes.
  bool removeRedundantTST(MachineBasicBlock &MBB) {
    bool Modified = false;
    for (MachineInstr &Test : make_early_inc_range(MBB)) {
      unsigned Opcode = Test.getOpcode();
      if (Opcode != M68k::TST8d && Opcode != M68k::TST16d &&
          Opcode != M68k::TST32d)
        continue;
      Register Reg = Test.getOperand(0).getReg();
      MachineBasicBlock::reverse_iterator I(Test.getIterator());
      for (; I != MBB.rend(); ++I) {
        if (I->isDebugInstr())
          continue;
        bool WritesReg = I->modifiesRegister(Reg, TRI);
        if (!WritesReg && !I->modifiesRegister(M68k::CCR, TRI))
          continue;
        StringRef Name = TII->getName(I->getOpcode());
        bool SetsTestFlags =
            (Name.starts_with("MOV8") || Name.starts_with("MOV16") ||
             Name.starts_with("MOV32") || Name == "MOVQ" ||
             Name.starts_with("AND") || Name.starts_with("OR") ||
             Name.starts_with("XOR")) &&
            !I->isCall() && I->getNumExplicitDefs() == 1;
        // The result must be the tested register itself, at the tested
        // width, and the instruction must write nothing else of it.
        if (WritesReg && SetsTestFlags && I->getOperand(0).isReg() &&
            I->getOperand(0).getReg() == Reg &&
            I->definesRegister(M68k::CCR, TRI) &&
            none_of(I->implicit_operands(), [&](const MachineOperand &MO) {
              return MO.isReg() && MO.isDef() && MO.getReg() != M68k::CCR;
            })) {
          I->findRegisterDefOperand(M68k::CCR, /*TRI=*/nullptr)
              ->setIsDead(false);
          Test.eraseFromParent();
          Modified = true;
        }
        break;
      }
    }
    return Modified;
  }

  /// The signed change \p MI makes to the stack pointer, or zero when it is
  /// not a plain stack adjustment.
  int64_t stackAdjustment(const MachineInstr &MI) const {
    Register SP = TRI->getStackRegister();
    switch (MI.getOpcode()) {
    default:
      return 0;
    case M68k::LEA32p:
      if (MI.getOperand(0).getReg() != SP || MI.getOperand(2).getReg() != SP)
        return 0;
      return MI.getOperand(1).getImm();
    case M68k::ADDQ32ai:
    case M68k::ADD32ai:
    case M68k::SUBQ32ai:
    case M68k::SUB32ai: {
      if (MI.getOperand(0).getReg() != SP || !MI.getOperand(2).isImm())
        return 0;
      int64_t Amount = MI.getOperand(2).getImm();
      bool IsSub =
          MI.getOpcode() == M68k::SUBQ32ai || MI.getOpcode() == M68k::SUB32ai;
      return IsSub ? -Amount : Amount;
    }
    }
  }

  /// When a frame holds nothing but saved registers, the stack adjustment
  /// and the MOVEM at offset zero are one instruction: MOVEM with
  /// predecrement to save, with postincrement to restore.
  bool foldStackAdjustment(MachineBasicBlock &MBB) {
    Register SP = TRI->getStackRegister();
    bool Modified = false;
    auto NextReal = [&](MachineBasicBlock::iterator I) {
      ++I;
      while (I != MBB.end() && (I->isCFIInstruction() || I->isDebugInstr()))
        ++I;
      return I;
    };
    for (auto I = MBB.begin(); I != MBB.end();) {
      MachineInstr &First = *I;
      auto NextI = NextReal(I);
      ++I;
      if (NextI == MBB.end())
        break;
      MachineInstr &Second = *NextI;
      // Save: SP -= 4n, then MOVEM of n registers to (SP).
      int64_t Down = stackAdjustment(First);
      bool IsStore = (Second.getOpcode() == M68k::MOVM32pm &&
                      Second.getOperand(0).getImm() == 0 &&
                      Second.getOperand(1).getReg() == SP) ||
                     (Second.getOpcode() == M68k::MOVM32jm &&
                      Second.getOperand(0).getReg() == SP);
      if (Down < 0 && IsStore) {
        uint64_t Mask =
            Second.getOperand(Second.getNumExplicitOperands() - 1).getImm();
        if (-Down != 4 * (int64_t)popcount(Mask))
          continue;
        BuildMI(MBB, Second, Second.getDebugLoc(), TII->get(M68k::MOVM32em))
            .addReg(SP)
            .addImm(Mask)
            .setMIFlags(First.getFlags());
        I = NextReal(NextI);
        // Keep the CFI between the two after the combined instruction.
        Second.eraseFromParent();
        First.eraseFromParent();
        Modified = true;
        continue;
      }
      // Restore: MOVEM of n registers from (SP), then SP += 4n.
      int64_t Up = stackAdjustment(Second);
      bool IsLoad = (First.getOpcode() == M68k::MOVM32mp &&
                     First.getOperand(1).getImm() == 0 &&
                     First.getOperand(2).getReg() == SP) ||
                    (First.getOpcode() == M68k::MOVM32mj &&
                     First.getOperand(1).getReg() == SP);
      if (Up > 0 && IsLoad) {
        uint64_t Mask = First.getOperand(0).getImm();
        // Loading the stack pointer itself would make the increment wrong.
        if (Up != 4 * (int64_t)popcount(Mask) || (Mask & 0x8000))
          continue;
        BuildMI(MBB, First, First.getDebugLoc(), TII->get(M68k::MOVM32mo))
            .addImm(Mask)
            .addReg(SP)
            .setMIFlags(Second.getFlags());
        I = NextReal(NextI);
        Second.eraseFromParent();
        First.eraseFromParent();
        Modified = true;
      }
    }
    return Modified;
  }

  /// A MOVEM of one register costs about twice a MOVE. Register spills use
  /// MOVEM because it leaves the condition codes alone; where they are dead,
  /// or the destination is an address register (MOVEA does not set them), a
  /// MOVE does the same job.
  bool lowerSingleRegisterMOVEM(MachineBasicBlock &MBB) {
    bool Modified = false;
    for (MachineInstr &MI : make_early_inc_range(MBB)) {
      bool IsLoad, HasOffset, Stepping = false;
      unsigned Opcode = MI.getOpcode();
      // A word MOVEM is the spill of a word or byte register: nothing reads
      // the upper half MOVEM.W would sign-extend into on a load.
      bool IsWord = Opcode == M68k::MOVM16jm || Opcode == M68k::MOVM16pm ||
                    Opcode == M68k::MOVM16mj || Opcode == M68k::MOVM16mp;
      switch (Opcode) {
      default:
        continue;
      case M68k::MOVM16jm:
      case M68k::MOVM32jm:
        IsLoad = false;
        HasOffset = false;
        break;
      case M68k::MOVM16pm:
      case M68k::MOVM32pm:
        IsLoad = false;
        HasOffset = true;
        break;
      case M68k::MOVM16mj:
      case M68k::MOVM32mj:
        IsLoad = true;
        HasOffset = false;
        break;
      case M68k::MOVM16mp:
      case M68k::MOVM32mp:
        IsLoad = true;
        HasOffset = true;
        break;
      // Predecrement store and postincrement load.
      case M68k::MOVM32em:
        IsLoad = false;
        HasOffset = false;
        Stepping = true;
        break;
      case M68k::MOVM32mo:
        IsLoad = true;
        HasOffset = false;
        Stepping = true;
        break;
      }
      unsigned MaskIndex = IsLoad ? 0 : (HasOffset ? 2 : 1);
      unsigned BaseIndex = IsLoad ? (HasOffset ? 2 : 1) : (HasOffset ? 1 : 0);
      uint64_t Mask = MI.getOperand(MaskIndex).getImm();
      if (!isPowerOf2_64(Mask))
        continue;
      Register Base = MI.getOperand(BaseIndex).getReg();
      int64_t Offset = HasOffset ? MI.getOperand(IsLoad ? 1 : 0).getImm() : 0;
      Register Reg = M68k::SPILLRegClass.getRegister(countr_zero(Mask));
      if (TRI->getSpillRegisterOrder(Reg) != (int)countr_zero(Mask))
        continue;
      bool IsAddress = M68k::AR32RegClass.contains(Reg);
      // ponytail: word moves to and from address registers stay MOVEM.
      if (IsWord && IsAddress)
        continue;
      bool SetsCCR = !(IsLoad && IsAddress);
      if (SetsCCR && !TII->isCCRDead(MBB, std::next(MI.getIterator())))
        continue;
      if (IsWord) {
        Reg = TRI->getSubReg(Reg, M68k::MxSubRegIndex16Lo);
        if (IsLoad)
          Opcode = Offset ? M68k::MOV16rp : M68k::MOV16rj;
        else
          Opcode = Offset ? M68k::MOV16pr : M68k::MOV16jr;
      } else if (Stepping)
        Opcode = IsLoad ? (IsAddress ? M68k::MOV32ao : M68k::MOV32ro)
                        : M68k::MOV32er;
      else if (IsLoad)
        Opcode = Offset ? (IsAddress ? M68k::MOV32ap : M68k::MOV32rp)
                        : (IsAddress ? M68k::MOV32aj : M68k::MOV32rj);
      else
        Opcode = Offset ? M68k::MOV32pr : M68k::MOV32jr;
      MachineInstrBuilder New =
          BuildMI(MBB, MI, MI.getDebugLoc(), TII->get(Opcode));
      if (IsLoad)
        New.addReg(Reg, RegState::Define);
      if (Offset)
        New.addImm(Offset);
      New.addReg(Base);
      if (!IsLoad)
        New.addReg(Reg);
      if (SetsCCR)
        New->findRegisterDefOperand(M68k::CCR, /*TRI=*/nullptr)->setIsDead();
      MI.eraseFromParent();
      Modified = true;
    }
    return Modified;
  }

  bool ProcessMI(MachineBasicBlock &MBB, MachineBasicBlock::iterator MI,
                 MOVEMState &State, unsigned Mask, int Offset, unsigned Reg,
                 bool IsStore = false) {
    // Offset updates below assume each instruction transfers one register.
    if (!isPowerOf2_32(Mask)) {
      if (State.hasBase()) {
        State.setEnd(MI);
        Finish(MBB, State);
      }
      return false;
    }
    if (State.hasBase()) {
      // If current Type, Reg, Offset and Mask is in proper order  then
      // merge in the state
      MOVEMState Temp = State;
      if (State.isStore() == IsStore && State.getBase() == Reg &&
          State.update(Offset, Mask)) {
        return true;
        // Otherwise we Finish processing of the current MOVEM sequance and
        // start a new one
      } else {
        State = Temp;
        State.setEnd(MI);
        Finish(MBB, State);
        return ProcessMI(MBB, MI, State, Mask, Offset, Reg, IsStore);
      }
      // If this is the first instruction is sequance then initialize the State
    } else if (Reg == TRI->getStackRegister() ||
               Reg == TRI->getBaseRegister() ||
               Reg == TRI->getFrameRegister(*MBB.getParent())) {
      State.setBegin(MI);
      State.setBase(Reg);
      State.update(Offset, Mask);
      IsStore ? State.setStore() : State.setLoad();
      return true;
    }
    return false;
  }

  bool runOnMachineFunction(MachineFunction &MF) override {
    STI = &MF.getSubtarget<M68kSubtarget>();
    TII = STI->getInstrInfo();
    TRI = STI->getRegisterInfo();
    MFI = MF.getInfo<M68kMachineFunctionInfo>();
    FL = STI->getFrameLowering();

    bool Modified = false;

    MOVEMState State;

    unsigned Mask = 0;
    unsigned Reg = 0;
    int Offset = 0;

    for (auto &MBB : MF) {
      auto MI = MBB.begin(), E = MBB.end();
      while (MI != E) {
        // Processing might change current instruction, save next first
        auto NMI = std::next(MI);
        switch (MI->getOpcode()) {
        default:
          if (State.hasBase()) {
            State.setEnd(MI);
            Finish(MBB, State);
            Modified = true;
          }
          break;
        case M68k::MOVM32jm:
          Mask = MI->getOperand(1).getImm();
          Reg = MI->getOperand(0).getReg();
          Offset = 0;
          Modified |= ProcessMI(MBB, MI, State, Mask, Offset, Reg, true);
          break;
        case M68k::MOVM32pm:
          Mask = MI->getOperand(2).getImm();
          Reg = MI->getOperand(1).getReg();
          Offset = MI->getOperand(0).getImm();
          Modified |= ProcessMI(MBB, MI, State, Mask, Offset, Reg, true);
          break;
        case M68k::MOVM32mj:
          Mask = MI->getOperand(0).getImm();
          Reg = MI->getOperand(1).getReg();
          Offset = 0;
          Modified |= ProcessMI(MBB, MI, State, Mask, Offset, Reg, false);
          break;
        case M68k::MOVM32mp:
          Mask = MI->getOperand(0).getImm();
          Reg = MI->getOperand(2).getReg();
          Offset = MI->getOperand(1).getImm();
          Modified |= ProcessMI(MBB, MI, State, Mask, Offset, Reg, false);
          break;
        }
        MI = NMI;
      }

      if (State.hasBase()) {
        State.setEnd(MI);
        Finish(MBB, State);
      }
      if (!M68k::tuningOff(M68k::TuneStackAdjustFold))
        Modified |= foldStackAdjustment(MBB);
      if (!M68k::tuningOff(M68k::TuneSingleMOVEM))
        Modified |= lowerSingleRegisterMOVEM(MBB);
      if (!M68k::tuningOff(M68k::TuneRedundantTST))
        Modified |= removeRedundantTST(MBB);
      if (!M68k::tuningOff(M68k::TuneCompareBySUBQ))
        Modified |= shrinkCompare(MBB);
      Modified |= foldLoadIntoStore(MBB);
    }

    return Modified;
  }
};

char M68kCollapseMOVEM::ID = 0;
} // anonymous namespace.

INITIALIZE_PASS(M68kCollapseMOVEM, DEBUG_TYPE, PASS_NAME, false, false)

/// Returns an instance of the pseudo instruction expansion pass.
FunctionPass *llvm::createM68kCollapseMOVEMPass() {
  return new M68kCollapseMOVEM();
}
