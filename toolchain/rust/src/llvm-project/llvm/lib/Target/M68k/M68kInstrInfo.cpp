//===-- M68kInstrInfo.cpp - M68k Instruction Information --------*- C++ -*-===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//
///
/// \file
/// This file contains the M68k declaration of the TargetInstrInfo class.
///
//===----------------------------------------------------------------------===//

#include "M68kInstrInfo.h"

#include "M68kSubtarget.h"

#include "M68kInstrBuilder.h"
#include "M68kMachineFunction.h"
#include "M68kTargetMachine.h"
#include "MCTargetDesc/M68kMCCodeEmitter.h"

#include "llvm/ADT/STLExtras.h"
#include "llvm/ADT/ScopeExit.h"
#include "llvm/CodeGen/LivePhysRegs.h"
#include "llvm/CodeGen/LiveVariables.h"
#include "llvm/CodeGen/MachineInstrBuilder.h"
#include "llvm/CodeGen/MachineOperand.h"
#include "llvm/CodeGen/MachineRegisterInfo.h"
#include "llvm/CodeGenTypes/MachineValueType.h"
#include "llvm/MC/TargetRegistry.h"
#include "llvm/Support/ErrorHandling.h"
#include "llvm/Support/Regex.h"

#include <functional>

using namespace llvm;

#define DEBUG_TYPE "M68k-instr-info"

#define GET_INSTRINFO_CTOR_DTOR
#include "M68kGenInstrInfo.inc"

// Pin the vtable to this file.
void M68kInstrInfo::anchor() {}

M68kInstrInfo::M68kInstrInfo(const M68kSubtarget &STI)
    : M68kGenInstrInfo(STI, RI, M68k::ADJCALLSTACKDOWN, M68k::ADJCALLSTACKUP, 0,
                       M68k::RET),
      Subtarget(STI), RI(STI) {}

static M68k::CondCode getCondFromBranchOpc(unsigned BrOpc) {
  switch (BrOpc) {
  default:
    return M68k::COND_INVALID;
  case M68k::Beq8:
    return M68k::COND_EQ;
  case M68k::Bne8:
    return M68k::COND_NE;
  case M68k::Blt8:
    return M68k::COND_LT;
  case M68k::Ble8:
    return M68k::COND_LE;
  case M68k::Bgt8:
    return M68k::COND_GT;
  case M68k::Bge8:
    return M68k::COND_GE;
  case M68k::Bcs8:
    return M68k::COND_CS;
  case M68k::Bls8:
    return M68k::COND_LS;
  case M68k::Bhi8:
    return M68k::COND_HI;
  case M68k::Bcc8:
    return M68k::COND_CC;
  case M68k::Bmi8:
    return M68k::COND_MI;
  case M68k::Bpl8:
    return M68k::COND_PL;
  case M68k::Bvs8:
    return M68k::COND_VS;
  case M68k::Bvc8:
    return M68k::COND_VC;
  }
}

bool M68kInstrInfo::AnalyzeBranchImpl(MachineBasicBlock &MBB,
                                      MachineBasicBlock *&TBB,
                                      MachineBasicBlock *&FBB,
                                      SmallVectorImpl<MachineOperand> &Cond,
                                      bool AllowModify) const {

  auto UncondBranch =
      std::pair<MachineBasicBlock::reverse_iterator, MachineBasicBlock *>{
          MBB.rend(), nullptr};

  // Erase any instructions if allowed at the end of the scope.
  std::vector<std::reference_wrapper<llvm::MachineInstr>> EraseList;
  llvm::scope_exit FinalizeOnReturn([&EraseList] {
    for (auto &Ref : EraseList)
      Ref.get().eraseFromParent();
  });

  // Start from the bottom of the block and work up, examining the
  // terminator instructions.
  for (auto iter = MBB.rbegin(); iter != MBB.rend(); iter = std::next(iter)) {

    unsigned Opcode = iter->getOpcode();

    if (iter->isDebugInstr())
      continue;

    // Working from the bottom, when we see a non-terminator instruction, we're
    // done.
    if (!isUnpredicatedTerminator(*iter))
      break;

    // A terminator that isn't a branch can't easily be handled by this
    // analysis.
    if (!iter->isBranch())
      return true;

    // Handle unconditional branches.
    if (Opcode == M68k::BRA8 || Opcode == M68k::BRA16) {
      if (!iter->getOperand(0).isMBB())
        return true;
      UncondBranch = {iter, iter->getOperand(0).getMBB()};

      // TBB is used to indicate the unconditional destination.
      TBB = UncondBranch.second;

      if (!AllowModify)
        continue;

      // If the block has any instructions after a JMP, erase them.
      EraseList.insert(EraseList.begin(), MBB.rbegin(), iter);

      Cond.clear();
      FBB = nullptr;

      // Erase the JMP if it's equivalent to a fall-through.
      if (MBB.isLayoutSuccessor(UncondBranch.second)) {
        TBB = nullptr;
        EraseList.push_back(*iter);
        UncondBranch = {MBB.rend(), nullptr};
      }

      continue;
    }

    // Handle conditional branches.
    auto BranchCode = M68k::GetCondFromBranchOpc(Opcode);

    // Can't handle indirect branch.
    if (BranchCode == M68k::COND_INVALID)
      return true;

    // In practice we should never have an undef CCR operand, if we do
    // abort here as we are not prepared to preserve the flag.
    // ??? Is this required?
    // if (iter->getOperand(1).isUndef())
    //   return true;

    // Working from the bottom, handle the first conditional branch.
    if (Cond.empty()) {
      if (!iter->getOperand(0).isMBB())
        return true;
      MachineBasicBlock *CondBranchTarget = iter->getOperand(0).getMBB();

      // If we see something like this:
      //
      //     bcc l1
      //     bra l2
      //     ...
      //   l1:
      //     ...
      //   l2:
      if (UncondBranch.first != MBB.rend()) {

        assert(std::next(UncondBranch.first) == iter && "Wrong block layout.");

        // And we are allowed to modify the block and the target block of the
        // conditional branch is the direct successor of this block:
        //
        //     bcc l1
        //     bra l2
        //   l1:
        //     ...
        //   l2:
        //
        // we change it to this if allowed:
        //
        //     bncc l2
        //   l1:
        //     ...
        //   l2:
        //
        // Which is a bit more efficient.
        if (AllowModify && MBB.isLayoutSuccessor(CondBranchTarget)) {

          BranchCode = GetOppositeBranchCondition(BranchCode);
          unsigned BNCC = GetCondBranchFromCond(BranchCode);

          BuildMI(MBB, *UncondBranch.first, MBB.rfindDebugLoc(iter), get(BNCC))
              .addMBB(UncondBranch.second);

          EraseList.push_back(*iter);
          EraseList.push_back(*UncondBranch.first);

          TBB = UncondBranch.second;
          FBB = nullptr;
          Cond.push_back(MachineOperand::CreateImm(BranchCode));

          // Otherwise preserve TBB, FBB and Cond as requested
        } else {
          TBB = CondBranchTarget;
          FBB = UncondBranch.second;
          Cond.push_back(MachineOperand::CreateImm(BranchCode));
        }

        UncondBranch = {MBB.rend(), nullptr};
        continue;
      }

      TBB = CondBranchTarget;
      FBB = nullptr;
      Cond.push_back(MachineOperand::CreateImm(BranchCode));

      continue;
    }

    // Handle subsequent conditional branches. Only handle the case where all
    // conditional branches branch to the same destination and their condition
    // opcodes fit one of the special multi-branch idioms.
    assert(Cond.size() == 1);
    assert(TBB);

    // If the conditions are the same, we can leave them alone.
    auto OldBranchCode = static_cast<M68k::CondCode>(Cond[0].getImm());
    if (!iter->getOperand(0).isMBB())
      return true;
    auto NewTBB = iter->getOperand(0).getMBB();
    if (OldBranchCode == BranchCode && TBB == NewTBB)
      continue;

    // If they differ we cannot do much here.
    return true;
  }

  return false;
}

bool M68kInstrInfo::analyzeBranch(MachineBasicBlock &MBB,
                                  MachineBasicBlock *&TBB,
                                  MachineBasicBlock *&FBB,
                                  SmallVectorImpl<MachineOperand> &Cond,
                                  bool AllowModify) const {
  return AnalyzeBranchImpl(MBB, TBB, FBB, Cond, AllowModify);
}

unsigned M68kInstrInfo::removeBranch(MachineBasicBlock &MBB,
                                     int *BytesRemoved) const {
  assert(!BytesRemoved && "code size not handled");

  MachineBasicBlock::iterator I = MBB.end();
  unsigned Count = 0;

  while (I != MBB.begin()) {
    --I;
    if (I->isDebugValue())
      continue;
    if (I->getOpcode() != M68k::BRA8 &&
        getCondFromBranchOpc(I->getOpcode()) == M68k::COND_INVALID)
      break;
    // Remove the branch.
    I->eraseFromParent();
    I = MBB.end();
    ++Count;
  }

  return Count;
}

unsigned M68kInstrInfo::insertBranch(
    MachineBasicBlock &MBB, MachineBasicBlock *TBB, MachineBasicBlock *FBB,
    ArrayRef<MachineOperand> Cond, const DebugLoc &DL, int *BytesAdded) const {
  // Shouldn't be a fall through.
  assert(TBB && "InsertBranch must not be told to insert a fallthrough");
  assert((Cond.size() == 1 || Cond.size() == 0) &&
         "M68k branch conditions have one component!");
  assert(!BytesAdded && "code size not handled");

  if (Cond.empty()) {
    // Unconditional branch?
    assert(!FBB && "Unconditional branch with multiple successors!");
    BuildMI(&MBB, DL, get(M68k::BRA8)).addMBB(TBB);
    return 1;
  }

  // If FBB is null, it is implied to be a fall-through block.
  bool FallThru = FBB == nullptr;

  // Conditional branch.
  unsigned Count = 0;
  M68k::CondCode CC = (M68k::CondCode)Cond[0].getImm();
  unsigned Opc = GetCondBranchFromCond(CC);
  BuildMI(&MBB, DL, get(Opc)).addMBB(TBB);
  ++Count;
  if (!FallThru) {
    // Two-way Conditional branch. Insert the second branch.
    BuildMI(&MBB, DL, get(M68k::BRA8)).addMBB(FBB);
    ++Count;
  }
  return Count;
}

void M68kInstrInfo::AddSExt(MachineBasicBlock &MBB,
                            MachineBasicBlock::iterator I, DebugLoc DL,
                            unsigned Reg, MVT From, MVT To) const {
  if (From == MVT::i8) {
    unsigned R = Reg;
    // EXT16 requires i16 register
    if (To == MVT::i32) {
      R = RI.getSubReg(Reg, M68k::MxSubRegIndex16Lo);
      assert(R && "No viable SUB register available");
    }
    BuildMI(MBB, I, DL, get(M68k::EXT16), R).addReg(R);
  }

  if (To == MVT::i32)
    BuildMI(MBB, I, DL, get(M68k::EXT32), Reg).addReg(Reg);
}

void M68kInstrInfo::AddZExt(MachineBasicBlock &MBB,
                            MachineBasicBlock::iterator I, DebugLoc DL,
                            unsigned Reg, MVT From, MVT To) const {

  unsigned Mask, And;
  if (From == MVT::i8)
    Mask = 0xFF;
  else
    Mask = 0xFFFF;

  if (To == MVT::i16)
    And = M68k::AND16di;
  else // i32
    And = M68k::AND32di;

  // TODO use xor r,r to decrease size
  BuildMI(MBB, I, DL, get(And), Reg).addReg(Reg).addImm(Mask);
}

// Convert MOVI to the appropriate instruction (sequence) for setting
// the register to an immediate value.
bool M68kInstrInfo::ExpandMOVI(MachineInstrBuilder &MIB, MVT MVTSize) const {
  Register Reg = MIB->getOperand(0).getReg();
  int64_t Imm = MIB->getOperand(1).getImm();
  bool IsAddressReg = false;

  const auto *DR32 = RI.getRegClass(M68k::DR32RegClassID);
  const auto *AR32 = RI.getRegClass(M68k::AR32RegClassID);
  const auto *AR16 = RI.getRegClass(M68k::AR16RegClassID);

  if (AR16->contains(Reg) || AR32->contains(Reg))
    IsAddressReg = true;

  // We need to assign to the full register to make IV happy
  Register SReg =
      MVTSize == MVT::i32
          ? Reg
          : Register(RI.getMatchingMegaReg(Reg, IsAddressReg ? AR32 : DR32));
  assert(SReg && "No viable MEGA register available");

  LLVM_DEBUG(dbgs() << "Expand " << *MIB.getInstr() << " to ");

  // Sign extention doesn't matter if we only use the bottom 8 bits
  if (MVTSize == MVT::i8 || (!IsAddressReg && Imm >= -128 && Imm <= 127)) {
    LLVM_DEBUG(dbgs() << "MOVEQ\n");

    MIB->setDesc(get(M68k::MOVQ));
    MIB->getOperand(0).setReg(SReg);

    // Counter the effects of sign-extension with a bitwise not.
    // This is only faster and smaller for 32 bit values.
  } else if (DR32->contains(Reg) && isUInt<8>(Imm)) {
    LLVM_DEBUG(dbgs() << "MOVEQ and NOT\n");

    MachineBasicBlock &MBB = *MIB->getParent();
    DebugLoc DL = MIB->getDebugLoc();

    unsigned SubReg = RI.getSubReg(Reg, M68k::MxSubRegIndex8Lo);
    assert(SubReg && "No viable SUB register available");

    BuildMI(MBB, MIB.getInstr(), DL, get(M68k::MOVQ), SReg).addImm(~Imm & 0xFF);
    BuildMI(MBB, MIB.getInstr(), DL, get(M68k::NOT8d), SubReg).addReg(SubReg);

    MIB->removeFromParent();

    // Special case for setting address register to NULL (0)
  } else if (IsAddressReg && Imm == 0) {
    LLVM_DEBUG(dbgs() << "SUBA\n");

    MachineBasicBlock &MBB = *MIB->getParent();
    DebugLoc DL = MIB->getDebugLoc();

    BuildMI(MBB, MIB.getInstr(), DL, get(M68k::SUB32ar), SReg)
        .addReg(SReg, RegState::Undef)
        .addReg(SReg, RegState::Undef);

    MIB->removeFromParent();

    // movea.w implicitly sign extends to the full register width,
    // so exploit that if the immediate fits in the correct range.
    //
    // TODO: use lea imm.w, %an for further constants when 16-bit
    // absolute addressing is implemented.
  } else if (AR32->contains(Reg) && isInt<16>(Imm)) {
    LLVM_DEBUG(dbgs() << "MOVEA w/ implicit extend\n");

    unsigned SubReg = RI.getSubReg(Reg, M68k::MxSubRegIndex16Lo);
    assert(SubReg && "No viable SUB register available");

    MIB->setDesc(get(M68k::MOV16ai));
    MIB->getOperand(0).setReg(SubReg);

    // Fall back to a move with immediate
  } else {
    LLVM_DEBUG(dbgs() << "MOVE\n");
    MIB->setDesc(get(MVTSize == MVT::i16 ? M68k::MOV16ri : M68k::MOV32ri));
  }

  return true;
}

bool M68kInstrInfo::ExpandMOVX_RR(MachineInstrBuilder &MIB, MVT MVTDst,
                                  MVT MVTSrc) const {
  unsigned Move = MVTDst == MVT::i16 ? M68k::MOV16rr : M68k::MOV32rr;
  Register Dst = MIB->getOperand(0).getReg();
  Register Src = MIB->getOperand(1).getReg();

  assert(Dst != Src && "You cannot use the same Regs with MOVX_RR");

  const auto &TRI = getRegisterInfo();

  const auto *RCDst = TRI.getMaximalPhysRegClass(Dst, MVTDst);
  const auto *RCSrc = TRI.getMaximalPhysRegClass(Src, MVTSrc);

  assert(RCDst && RCSrc && "Wrong use of MOVX_RR");
  assert(RCDst != RCSrc && "You cannot use the same Reg Classes with MOVX_RR");
  (void)RCSrc;

  // We need to find the super source register that matches the size of Dst
  unsigned SSrc = RI.getMatchingMegaReg(Src, RCDst);
  assert(SSrc && "No viable MEGA register available");

  // If it happens to that super source register is the destination register
  // we do nothing
  if (Dst == SSrc) {
    LLVM_DEBUG(dbgs() << "Remove " << *MIB.getInstr() << '\n');
    MIB->eraseFromParent();
  } else { // otherwise we need to MOV
    LLVM_DEBUG(dbgs() << "Expand " << *MIB.getInstr() << " to MOV\n");
    MIB->setDesc(get(Move));
    MIB->getOperand(1).setReg(SSrc);
  }

  return true;
}

/// Expand SExt MOVE pseudos into a MOV and a EXT if the operands are two
/// different registers or just EXT if it is the same register
bool M68kInstrInfo::ExpandMOVSZX_RR(MachineInstrBuilder &MIB, bool IsSigned,
                                    MVT MVTDst, MVT MVTSrc) const {
  LLVM_DEBUG(dbgs() << "Expand " << *MIB.getInstr() << " to ");

  unsigned Move;

  if (MVTDst == MVT::i16)
    Move = M68k::MOV16rr;
  else // i32
    Move = M68k::MOV32rr;

  Register Dst = MIB->getOperand(0).getReg();
  Register Src = MIB->getOperand(1).getReg();

  assert(Dst != Src && "You cannot use the same Regs with MOVSX_RR");

  const auto &TRI = getRegisterInfo();

  const auto *RCDst = TRI.getMaximalPhysRegClass(Dst, MVTDst);
  const auto *RCSrc = TRI.getMaximalPhysRegClass(Src, MVTSrc);

  assert(RCDst && RCSrc && "Wrong use of MOVSX_RR");
  assert(RCDst != RCSrc && "You cannot use the same Reg Classes with MOVSX_RR");
  (void)RCSrc;

  // We need to find the super source register that matches the size of Dst
  unsigned SSrc = RI.getMatchingMegaReg(Src, RCDst);
  assert(SSrc && "No viable MEGA register available");

  MachineBasicBlock &MBB = *MIB->getParent();
  DebugLoc DL = MIB->getDebugLoc();

  // Zero extension to 32 bits into another register: MOVEQ #0 and a narrow
  // move are four bytes; a long move and a mask are eight.
  if (!M68k::tuningOff(M68k::TuneZeroExtendRegisterCopy) && !IsSigned &&
      Dst != SSrc && MVTDst == MVT::i32 && M68k::DR32RegClass.contains(Dst)) {
    unsigned SubDst =
        RI.getSubReg(Dst, MVTSrc == MVT::i8 ? M68k::MxSubRegIndex8Lo
                                            : M68k::MxSubRegIndex16Lo);
    BuildMI(MBB, MIB.getInstr(), DL, get(M68k::MOVQ), Dst).addImm(0);
    BuildMI(MBB, MIB.getInstr(), DL,
            get(MVTSrc == MVT::i8 ? M68k::MOV8dd : M68k::MOV16rr), SubDst)
        .addReg(Src)
        .addReg(Dst, RegState::Implicit)
        .addReg(Dst, RegState::ImplicitDefine);
    MIB->eraseFromParent();
    return true;
  }

  if (Dst != SSrc) {
    LLVM_DEBUG(dbgs() << "Move and " << '\n');
    BuildMI(MBB, MIB.getInstr(), DL, get(Move), Dst).addReg(SSrc);
  }

  if (IsSigned) {
    LLVM_DEBUG(dbgs() << "Sign Extend" << '\n');
    AddSExt(MBB, MIB.getInstr(), DL, Dst, MVTSrc, MVTDst);
  } else {
    LLVM_DEBUG(dbgs() << "Zero Extend" << '\n');
    AddZExt(MBB, MIB.getInstr(), DL, Dst, MVTSrc, MVTDst);
  }

  MIB->eraseFromParent();

  return true;
}

bool M68kInstrInfo::ExpandMOVSZX_RM(MachineInstrBuilder &MIB, bool IsSigned,
                                    const MCInstrDesc &Desc, MVT MVTDst,
                                    MVT MVTSrc) const {
  LLVM_DEBUG(dbgs() << "Expand " << *MIB.getInstr() << " to LOAD and ");

  Register Dst = MIB->getOperand(0).getReg();

  // We need the subreg of Dst to make instruction verifier happy because the
  // real machine instruction consumes and produces values of the same size and
  // the registers the will be used here fall into different classes and this
  // makes IV cry. We could use a bigger operation, but this will put some
  // pressure on cache and memory, so no.
  unsigned SubDst =
      RI.getSubReg(Dst, MVTSrc == MVT::i8 ? M68k::MxSubRegIndex8Lo
                                          : M68k::MxSubRegIndex16Lo);
  assert(SubDst && "No viable SUB register available");

  // Make this a plain move
  MIB->setDesc(Desc);
  MIB->getOperand(0).setReg(SubDst);

  MachineBasicBlock::iterator I = MIB.getInstr();
  MachineBasicBlock &MBB = *MIB->getParent();
  DebugLoc DL = MIB->getDebugLoc();

  // Zero extension to 32 bits: clear the register with MOVEQ first, unless
  // the address needs it. That is two bytes; masking afterwards is six.
  if (!M68k::tuningOff(M68k::TuneZeroExtendMemoryLoad) && !IsSigned &&
      MVTDst == MVT::i32 && M68k::DR32RegClass.contains(Dst)) {
    bool AddressUsesDst = false;
    for (const MachineOperand &MO : llvm::drop_begin(MIB->operands()))
      if (MO.isReg() && MO.getReg() && RI.regsOverlap(MO.getReg(), Dst))
        AddressUsesDst = true;
    if (!AddressUsesDst) {
      BuildMI(MBB, I, DL, get(M68k::MOVQ), Dst).addImm(0);
      // The move now reads the upper part of Dst that MOVEQ cleared.
      MIB.addReg(Dst, RegState::Implicit);
      MIB.addReg(Dst, RegState::ImplicitDefine);
      return true;
    }
  }
  I++;

  if (IsSigned) {
    LLVM_DEBUG(dbgs() << "Sign Extend" << '\n');
    AddSExt(MBB, I, DL, Dst, MVTSrc, MVTDst);
  } else {
    LLVM_DEBUG(dbgs() << "Zero Extend" << '\n');
    AddZExt(MBB, I, DL, Dst, MVTSrc, MVTDst);
  }

  return true;
}

bool M68kInstrInfo::ExpandPUSH_POP(MachineInstrBuilder &MIB,
                                   const MCInstrDesc &Desc, bool IsPush) const {
  MachineBasicBlock::iterator I = MIB.getInstr();
  I++;
  MachineBasicBlock &MBB = *MIB->getParent();
  MachineOperand MO = MIB->getOperand(0);
  DebugLoc DL = MIB->getDebugLoc();
  if (IsPush)
    BuildMI(MBB, I, DL, Desc).addReg(RI.getStackRegister()).add(MO);
  else
    BuildMI(MBB, I, DL, Desc, MO.getReg()).addReg(RI.getStackRegister());

  MIB->eraseFromParent();
  return true;
}

bool M68kInstrInfo::ExpandMOVEM(MachineInstrBuilder &MIB,
                                const MCInstrDesc &Desc, bool IsRM) const {
  int Reg = 0, Offset = 0, Base = 0;
  auto DL = MIB->getDebugLoc();
  auto MI = MIB.getInstr();
  auto &MBB = *MIB->getParent();

  if (IsRM) {
    Reg = MIB->getOperand(0).getReg();
    Offset = MIB->getOperand(1).getImm();
    Base = MIB->getOperand(2).getReg();
  } else {
    Offset = MIB->getOperand(0).getImm();
    Base = MIB->getOperand(1).getReg();
    Reg = MIB->getOperand(2).getReg();
  }

  unsigned Mask = 1 << RI.getSpillRegisterOrder(Reg);
  if (IsRM) {
    BuildMI(MBB, MI, DL, Desc)
        .addImm(Mask)
        .addImm(Offset)
        .addReg(Base)
        .addReg(Reg, RegState::ImplicitDefine)
        .copyImplicitOps(*MIB);
  } else {
    BuildMI(MBB, MI, DL, Desc)
        .addImm(Offset)
        .addReg(Base)
        .addImm(Mask)
        .addReg(Reg, RegState::Implicit)
        .copyImplicitOps(*MIB);
  }

  MIB->eraseFromParent();

  return true;
}

/// Expand a single-def pseudo instruction to a two-addr
/// instruction with two undef reads of the register being defined.
/// This is used for mapping:
///   %d0 = SETCS_C32d
/// to:
///   %d0 = SUBX32dd %d0<undef>, %d0<undef>
///
static bool Expand2AddrUndef(MachineInstrBuilder &MIB,
                             const MCInstrDesc &Desc) {
  assert(Desc.getNumOperands() == 3 && "Expected two-addr instruction.");
  Register Reg = MIB->getOperand(0).getReg();
  MIB->setDesc(Desc);

  // MachineInstr::addOperand() will insert explicit operands before any
  // implicit operands.
  MIB.addReg(Reg, RegState::Undef).addReg(Reg, RegState::Undef);
  // But we don't trust that.
  assert(MIB->getOperand(1).getReg() == Reg &&
         MIB->getOperand(2).getReg() == Reg && "Misplaced operand");
  return true;
}

bool M68kInstrInfo::expandPostRAPseudo(MachineInstr &MI) const {
  MachineInstrBuilder MIB(*MI.getParent()->getParent(), MI);
  switch (MI.getOpcode()) {
  case M68k::PUSH8d:
    return ExpandPUSH_POP(MIB, get(M68k::MOV8ed), true);
  case M68k::PUSH16d:
    return ExpandPUSH_POP(MIB, get(M68k::MOV16er), true);
  case M68k::PUSH32r:
    return ExpandPUSH_POP(MIB, get(M68k::MOV32er), true);

  case M68k::POP8d:
    return ExpandPUSH_POP(MIB, get(M68k::MOV8do), false);
  case M68k::POP16d:
    return ExpandPUSH_POP(MIB, get(M68k::MOV16ro), false);
  case M68k::POP32r:
    return ExpandPUSH_POP(MIB, get(M68k::MOV32ro), false);

  case M68k::FBRCC32:
  case M68k::FBRCC64:
  case M68k::FBRCC32Z:
  case M68k::FBRCC64Z: {
    // fcmp.x rhs, lhs ; fbcc target. Split here, after register allocation, so
    // nothing can come between the compare and the branch.
    bool IsZero = MI.getOpcode() == M68k::FBRCC32Z ||
                  MI.getOpcode() == M68k::FBRCC64Z;
    MachineBasicBlock &MBB = *MI.getParent();
    DebugLoc DL = MI.getDebugLoc();
    MachineOperand &LHS = MI.getOperand(0);
    // A value compared with itself for "is it a NaN" needs one operand.
    // FTST sets the NAN flag exactly as FCMP would. (FS-UAE also gets FCMP
    // of an infinity with itself wrong, and reports it unordered.)
    bool IsNaNTest = false;
    if (!IsZero && LHS.getReg() == MI.getOperand(1).getReg()) {
      int64_t Cond = MI.getOperand(2).getImm();
      IsNaNTest = Cond == M68k::FCOND_UN || Cond == M68k::FCOND_OR;
    }
    if (IsZero || IsNaNTest) {
      BuildMI(MBB, MI, DL, get(M68k::FTST80fp))
          .addReg(LHS.getReg(), getKillRegState(LHS.isKill()));
    } else {
      MachineOperand &RHS = MI.getOperand(1);
      bool Same = LHS.getReg() == RHS.getReg();
      BuildMI(MBB, MI, DL, get(M68k::FCMP80fp_fp))
          .addReg(RHS.getReg(), getKillRegState(RHS.isKill() && !Same))
          .addReg(LHS.getReg(), getKillRegState(LHS.isKill()));
    }
    unsigned CCIdx = IsZero ? 1 : 2;
    BuildMI(MBB, MI, DL,
            get(M68k::GetFBccFromFPCond(MI.getOperand(CCIdx).getImm())))
        .add(MI.getOperand(CCIdx + 1));
    MI.eraseFromParent();
    return true;
  }

  case M68k::SETCS_C8d:
    return Expand2AddrUndef(MIB, get(M68k::SUBX8dd));
  case M68k::SETCS_C16d:
    return Expand2AddrUndef(MIB, get(M68k::SUBX16dd));
  case M68k::SETCS_C32d:
    return Expand2AddrUndef(MIB, get(M68k::SUBX32dd));
  }
  return false;
}

bool M68kInstrInfo::isPCRelRegisterOperandLegal(
    const MachineOperand &MO) const {
  assert(MO.isReg());

  // Check whether this MO belongs to an instruction with addressing mode 'k',
  // Refer to TargetInstrInfo.h for more information about this function.

  const MachineInstr *MI = MO.getParent();
  const unsigned NameIndices = M68kInstrNameIndices[MI->getOpcode()];
  StringRef InstrName(&M68kInstrNameData[NameIndices]);
  const unsigned OperandNo = MO.getOperandNo();

  // If this machine operand is the 2nd operand, then check
  // whether the instruction has destination addressing mode 'k'.
  if (OperandNo == 1)
    return Regex("[A-Z]+(8|16|32)k[a-z](_TC)?$").match(InstrName);

  // If this machine operand is the last one, then check
  // whether the instruction has source addressing mode 'k'.
  if (OperandNo == MI->getNumExplicitOperands() - 1)
    return Regex("[A-Z]+(8|16|32)[a-z]k(_TC)?$").match(InstrName);

  return false;
}

/// True when \p MI really writes the condition codes. Instructions whose
/// result goes to an address register (MOVEA, ADDA, SUBA, ADDQ, SUBQ) are
/// described as defining CCR but leave it alone, and code generation relies on
/// that: a compare can stay live across such a copy into the next block.
static bool writesCCR(const MachineInstr &MI, const TargetRegisterInfo &TRI) {
  if (!MI.modifiesRegister(M68k::CCR, &TRI))
    return false;
  if (MI.isCall() || MI.getNumExplicitDefs() == 0)
    return true;
  const MachineOperand &Def = MI.getOperand(0);
  return !(Def.isReg() && (M68k::AR32RegClass.contains(Def.getReg()) ||
                           M68k::AR16RegClass.contains(Def.getReg())));
}

static bool isCCRDeadFrom(MachineBasicBlock &MBB,
                          MachineBasicBlock::iterator Start,
                          const TargetRegisterInfo &TRI,
                          SmallPtrSetImpl<MachineBasicBlock *> &Visited) {
  for (auto I = Start; I != MBB.end(); ++I) {
    if (I->isDebugInstr())
      continue;
    if (I->readsRegister(M68k::CCR, &TRI))
      return false;
    if (writesCCR(*I, TRI))
      return true;
  }
  for (MachineBasicBlock *Successor : MBB.successors()) {
    if (!Visited.insert(Successor).second)
      continue;
    // Give up on long chains rather than search the whole function. The
    // limit has to cover the successors of an ordinary jump table.
    if (Visited.size() > 64 ||
        !isCCRDeadFrom(*Successor, Successor->begin(), TRI, Visited))
      return false;
  }
  return true;
}

bool M68kInstrInfo::isCCRDead(MachineBasicBlock &MBB,
                              MachineBasicBlock::iterator Start) const {
  SmallPtrSet<MachineBasicBlock *, 16> Visited;
  return isCCRDeadFrom(MBB, Start, RI, Visited);
}

void M68kInstrInfo::copyPhysReg(MachineBasicBlock &MBB,
                                MachineBasicBlock::iterator MI,
                                const DebugLoc &DL, Register DstReg,
                                Register SrcReg, bool KillSrc,
                                bool RenamableDest, bool RenamableSrc) const {
  const auto &Subtarget = MBB.getParent()->getSubtarget<M68kSubtarget>();
  unsigned Opc = 0;

  // COPY must leave CCR intact, but MOVE to a data register rewrites it.
  // Address register destinations encode as MOVEA, which does not.
  bool PreserveCCR = (M68k::DR32RegClass.contains(DstReg) ||
                      M68k::DR16RegClass.contains(DstReg) ||
                      M68k::DR8RegClass.contains(DstReg)) &&
                     SrcReg != M68k::CCR && SrcReg != M68k::SR &&
                     !isCCRDead(MBB, MI);

  // A copy between the compare and its branch can usually go in front of the
  // compare instead, where the flags are not yet live.
  auto FlagWriter = [&]() -> MachineInstr * {
    if (M68k::tuningOff(M68k::TuneCopyBeforeCompare))
      return nullptr;
    for (auto I = MI; I != MBB.begin();) {
      --I;
      if (I->isDebugInstr())
        continue;
      if (I->isCall() || I->readsRegister(DstReg, &RI) ||
          I->modifiesRegister(DstReg, &RI) || I->modifiesRegister(SrcReg, &RI))
        return nullptr;
      if (writesCCR(*I, RI))
        return I->readsRegister(M68k::CCR, &RI) ? nullptr : &*I;
    }
    return nullptr;
  };
  MachineInstr *Writer = PreserveCCR ? FlagWriter() : nullptr;

  // EXG leaves the condition codes alone. It moves a register the copy kills
  // for free, and an address register at the cost of a MOVEA to put it back;
  // both beat saving CCR on the stack. Not with SP, which must stay valid.
  if (PreserveCCR && !Writer && !M68k::tuningOff(M68k::TuneCopyByEXG) &&
      M68k::DR32RegClass.contains(DstReg) &&
      M68k::XR32RegClass.contains(SrcReg) && SrcReg != M68k::SP &&
      DstReg != SrcReg) {
    bool FromAddress = M68k::AR32RegClass.contains(SrcReg);
    if (KillSrc || FromAddress) {
      BuildMI(MBB, MI, DL, get(FromAddress ? M68k::EXG32da : M68k::EXG32dd))
          .addReg(DstReg, RegState::Define)
          .addReg(SrcReg, RegState::Define | getDeadRegState(KillSrc))
          .addReg(DstReg, RegState::Undef)
          .addReg(SrcReg, RegState::Kill);
      if (!KillSrc)
        BuildMI(MBB, MI, DL, get(M68k::MOV32ar), SrcReg).addReg(DstReg);
      return;
    }
  }

  // Data register to data register with the source still needed: go through
  // a free address register, since MOVEA and EXG both leave the flags alone.
  if (PreserveCCR && !Writer &&
      !M68k::tuningOff(M68k::TuneCopyByAddressRegister) &&
      M68k::DR32RegClass.contains(DstReg, SrcReg) && DstReg != SrcReg) {
    const MachineFunction &MF = *MBB.getParent();
    const MachineFrameInfo &MFI = MF.getFrameInfo();
    const MachineRegisterInfo &MRI = MF.getRegInfo();
    for (MCPhysReg Scratch :
         {M68k::A0, M68k::A1, M68k::A2, M68k::A3, M68k::A4, M68k::A5}) {
      if (MRI.isReserved(Scratch))
        continue;
      // A callee-saved register is free only if this function saves it.
      bool Saved = !RI.isCalleeSavedPhysReg(Scratch, MF);
      if (!Saved && MFI.isCalleeSavedInfoValid())
        for (const CalleeSavedInfo &Info : MFI.getCalleeSavedInfo())
          Saved |= Info.getReg() == Scratch;
      if (!Saved || MBB.computeRegisterLiveness(&RI, Scratch, MI, 16) !=
                        MachineBasicBlock::LQR_Dead)
        continue;
      BuildMI(MBB, MI, DL, get(M68k::MOV32ar), Scratch).addReg(SrcReg);
      BuildMI(MBB, MI, DL, get(M68k::EXG32da))
          .addReg(DstReg, RegState::Define)
          .addReg(Scratch, RegState::Define | RegState::Dead)
          .addReg(DstReg, RegState::Undef)
          .addReg(Scratch, RegState::Kill);
      return;
    }
  }

  auto EmitMove = [&](unsigned MoveOpc) {
    if (Writer) {
      BuildMI(MBB, Writer, DL, get(MoveOpc), DstReg).addReg(SrcReg);
      return;
    }
    if (PreserveCCR) {
      bool HasMoveFromCCR = Subtarget.atLeastM68010();
      BuildMI(MBB, MI, DL, get(HasMoveFromCCR ? M68k::MOV16ec : M68k::MOV16es))
          .addReg(M68k::SP)
          .addReg(HasMoveFromCCR ? M68k::CCR : M68k::SR)
          .addReg(M68k::SP, RegState::ImplicitDefine);
    }
    BuildMI(MBB, MI, DL, get(MoveOpc), DstReg)
        .addReg(SrcReg, getKillRegState(KillSrc));
    if (PreserveCCR) {
      // The saved CCR moved SP by two bytes before SP was copied.
      if (SrcReg == M68k::SP)
        BuildMI(MBB, MI, DL, get(M68k::ADD32di), DstReg)
            .addReg(DstReg)
            .addImm(2);
      BuildMI(MBB, MI, DL, get(M68k::MOV16co), M68k::CCR)
          .addReg(M68k::SP)
          .addReg(M68k::SP, RegState::ImplicitDefine);
    }
  };

  // FP register to FP register. FMOVE.X keeps any f32/f64 value exact.
  if (M68k::FPDR80RegClass.contains(DstReg, SrcReg)) {
    BuildMI(MBB, MI, DL, get(M68k::FMOV80fp_fp), DstReg)
        .addReg(SrcReg, getKillRegState(KillSrc));
    return;
  }

  // First deal with the normal symmetric copies.
  if (M68k::XR32RegClass.contains(DstReg, SrcReg))
    Opc = M68k::MOV32rr;
  else if (M68k::XR16RegClass.contains(DstReg, SrcReg))
    Opc = M68k::MOV16rr;
  else if (M68k::DR8RegClass.contains(DstReg, SrcReg))
    Opc = M68k::MOV8dd;

  if (Opc) {
    EmitMove(Opc);
    return;
  }

  // Now deal with asymmetrically sized copies. The cases that follow are upcast
  // moves.
  //
  // NOTE
  // These moves are not aware of type nature of these values and thus
  // won't do any SExt or ZExt and upper bits will basically contain garbage.
  MachineInstrBuilder MIB(*MBB.getParent(), MI);
  if (M68k::DR8RegClass.contains(SrcReg)) {
    if (M68k::XR16RegClass.contains(DstReg))
      Opc = M68k::MOVXd16d8;
    else if (M68k::XR32RegClass.contains(DstReg))
      Opc = M68k::MOVXd32d8;
  } else if (M68k::XR16RegClass.contains(SrcReg) &&
             M68k::XR32RegClass.contains(DstReg))
    Opc = M68k::MOVXd32d16;

  if (Opc) {
    EmitMove(Opc);
    return;
  }

  bool FromCCR = SrcReg == M68k::CCR;
  bool FromSR = SrcReg == M68k::SR;
  bool ToCCR = DstReg == M68k::CCR;
  bool ToSR = DstReg == M68k::SR;

  if (FromCCR) {
    Opc = M68k::MOV16dc;
    if (!Subtarget.atLeastM68010()) {
      Opc = M68k::MOV16ds;
      SrcReg = M68k::SR;
    }
    if (!M68k::DR8RegClass.contains(DstReg) &&
        !M68k::DR16RegClass.contains(DstReg) &&
        !M68k::DR32RegClass.contains(DstReg)) {
      LLVM_DEBUG(dbgs() << "Cannot copy CCR to " << RI.getName(DstReg) << '\n');
      llvm_unreachable("Invalid register for MOVE from CCR");
    }
  } else if (ToCCR) {
    Opc = M68k::MOV16cd;
    if (M68k::DR8RegClass.contains(SrcReg)) {
      // Promote used register to the next class
      SrcReg = getRegisterInfo().getMatchingSuperReg(
          SrcReg, M68k::MxSubRegIndex8Lo, &M68k::DR16RegClass);
    } else if (!M68k::DR16RegClass.contains(SrcReg) &&
               !M68k::DR32RegClass.contains(SrcReg)) {
      LLVM_DEBUG(dbgs() << "Cannot copy " << RI.getName(SrcReg) << " to CCR\n");
      llvm_unreachable("Invalid register for MOVE to CCR");
    }
  } else if (FromSR || ToSR) {
    llvm_unreachable("Cannot emit SR copy instruction");
  }

  if (Opc) {
    BuildMI(MBB, MI, DL, get(Opc), DstReg)
        .addReg(SrcReg, getKillRegState(KillSrc));
    return;
  }

  LLVM_DEBUG(dbgs() << "Cannot copy " << RI.getName(SrcReg) << " to "
                    << RI.getName(DstReg) << '\n');
  llvm_unreachable("Cannot emit physreg copy instruction");
}

namespace {
unsigned getLoadStoreRegOpcode(unsigned Reg, const TargetRegisterClass *RC,
                               const TargetRegisterInfo *TRI,
                               const M68kSubtarget &STI, bool load) {
  switch (TRI->getSpillSize(*RC)) {
  default:
    LLVM_DEBUG(
        dbgs() << "Cannot determine appropriate opcode for load/store to/from "
               << TRI->getName(Reg) << " of class " << TRI->getRegClassName(RC)
               << " with spill size " << TRI->getSpillSize(*RC) << '\n');
    llvm_unreachable("Unknown spill size");
  case 2:
    if (M68k::XR16RegClass.hasSubClassEq(RC))
      return load ? M68k::MOVM16mp_P : M68k::MOVM16pm_P;
    if (M68k::DR8RegClass.hasSubClassEq(RC))
      return load ? M68k::MOVM8mp_P : M68k::MOVM8pm_P;
    if (M68k::CCRCRegClass.hasSubClassEq(RC))
      return load ? M68k::MOVM16mp_P : M68k::MOVM16pm_P;
    llvm_unreachable("Unknown 2-byte regclass");
  case 4:
    if (M68k::FPDR32RegClass.hasSubClassEq(RC))
      return load ? M68k::FLD32p : M68k::FST32p;
    if (M68k::XR32RegClass.hasSubClassEq(RC))
      return load ? M68k::MOVM32mp_P : M68k::MOVM32pm_P;
    llvm_unreachable("Unknown 4-byte regclass");
  case 8:
    if (M68k::FPDR64RegClass.hasSubClassEq(RC))
      return load ? M68k::FLD64p : M68k::FST64p;
    llvm_unreachable("Unknown 8-byte regclass");
  }
}

unsigned getStoreRegOpcode(unsigned SrcReg, const TargetRegisterClass *RC,
                           const TargetRegisterInfo *TRI,
                           const M68kSubtarget &STI) {
  return getLoadStoreRegOpcode(SrcReg, RC, TRI, STI, false);
}

unsigned getLoadRegOpcode(unsigned DstReg, const TargetRegisterClass *RC,
                          const TargetRegisterInfo *TRI,
                          const M68kSubtarget &STI) {
  return getLoadStoreRegOpcode(DstReg, RC, TRI, STI, true);
}
} // end anonymous namespace

bool M68kInstrInfo::getStackSlotRange(const TargetRegisterClass *RC,
                                      unsigned SubIdx, unsigned &Size,
                                      unsigned &Offset,
                                      const MachineFunction &MF) const {
  // The slot size must be the maximum size so we can easily use MOVEM.L
  Size = 4;
  Offset = 0;
  return true;
}

void M68kInstrInfo::storeRegToStackSlot(
    MachineBasicBlock &MBB, MachineBasicBlock::iterator MI, Register SrcReg,
    bool IsKill, int FrameIndex, const TargetRegisterClass *RC, Register VReg,
    MachineInstr::MIFlag Flags) const {
  const MachineFrameInfo &MFI = MBB.getParent()->getFrameInfo();
  assert(MFI.getObjectSize(FrameIndex) >= TRI.getSpillSize(*RC) &&
         "Stack slot is too small to store");
  (void)MFI;

  unsigned Opc = getStoreRegOpcode(SrcReg, RC, &TRI, Subtarget);
  DebugLoc DL = MBB.findDebugLoc(MI);
  // FMOVE stores take the register first, like the assembly syntax.
  if (M68k::FPDR32RegClass.hasSubClassEq(RC) ||
      M68k::FPDR64RegClass.hasSubClassEq(RC)) {
    M68k::addFrameReference(
        BuildMI(MBB, MI, DL, get(Opc)).addReg(SrcReg, getKillRegState(IsKill)),
        FrameIndex);
    return;
  }
  // (0,FrameIndex) <- $reg
  M68k::addFrameReference(BuildMI(MBB, MI, DL, get(Opc)), FrameIndex)
      .addReg(SrcReg, getKillRegState(IsKill));
}

void M68kInstrInfo::loadRegFromStackSlot(MachineBasicBlock &MBB,
                                         MachineBasicBlock::iterator MI,
                                         Register DstReg, int FrameIndex,
                                         const TargetRegisterClass *RC,
                                         Register VReg, unsigned SubReg,
                                         MachineInstr::MIFlag Flags) const {
  const MachineFrameInfo &MFI = MBB.getParent()->getFrameInfo();
  assert(MFI.getObjectSize(FrameIndex) >= TRI.getSpillSize(*RC) &&
         "Stack slot is too small to load");
  (void)MFI;

  unsigned Opc = getLoadRegOpcode(DstReg, RC, &TRI, Subtarget);
  DebugLoc DL = MBB.findDebugLoc(MI);
  M68k::addFrameReference(BuildMI(MBB, MI, DL, get(Opc), DstReg), FrameIndex);
}

/// Return a virtual register initialized with the global base register
/// value. Output instructions required to initialize the register in the
/// function entry block, if necessary.
///
/// TODO Move this function to M68kMachineFunctionInfo.
unsigned M68kInstrInfo::getGlobalBaseReg(MachineFunction *MF) const {
  M68kMachineFunctionInfo *MxFI = MF->getInfo<M68kMachineFunctionInfo>();
  unsigned GlobalBaseReg = MxFI->getGlobalBaseReg();
  if (GlobalBaseReg != 0)
    return GlobalBaseReg;

  // Create the register. The code to initialize it is inserted later,
  // by the M68kGlobalBaseReg pass (below).
  //
  // NOTE
  // Normally M68k uses A5 register as global base pointer but this will
  // create unnecessary spill if we use less then 4 registers in code; since A5
  // is callee-save anyway we could try to allocate caller-save first and if
  // lucky get one, otherwise it does not really matter which callee-save to
  // use.
  MachineRegisterInfo &RegInfo = MF->getRegInfo();
  GlobalBaseReg = RegInfo.createVirtualRegister(&M68k::AR32_NOSPRegClass);
  MxFI->setGlobalBaseReg(GlobalBaseReg);
  return GlobalBaseReg;
}

std::pair<unsigned, unsigned>
M68kInstrInfo::decomposeMachineOperandsTargetFlags(unsigned TF) const {
  return std::make_pair(TF, 0u);
}

ArrayRef<std::pair<unsigned, const char *>>
M68kInstrInfo::getSerializableDirectMachineOperandTargetFlags() const {
  using namespace M68kII;
  static const std::pair<unsigned, const char *> TargetFlags[] = {
      {MO_ABSOLUTE_ADDRESS, "m68k-absolute"},
      {MO_PC_RELATIVE_ADDRESS, "m68k-pcrel"},
      {MO_GOT, "m68k-got"},
      {MO_GOTOFF, "m68k-gotoff"},
      {MO_GOTPCREL, "m68k-gotpcrel"},
      {MO_PLT, "m68k-plt"},
      {MO_TLSGD, "m68k-tlsgd"},
      {MO_TLSLD, "m68k-tlsld"},
      {MO_TLSLDM, "m68k-tlsldm"},
      {MO_TLSIE, "m68k-tlsie"},
      {MO_TLSLE, "m68k-tlsle"}};
  return ArrayRef(TargetFlags);
}

#undef DEBUG_TYPE
#define DEBUG_TYPE "m68k-create-global-base-reg"

#define PASS_NAME "M68k PIC Global Base Reg Initialization"

namespace {
/// This initializes the PIC global base register
struct M68kGlobalBaseReg : public MachineFunctionPass {
  static char ID;
  M68kGlobalBaseReg() : MachineFunctionPass(ID) {}

  bool runOnMachineFunction(MachineFunction &MF) override {
    const M68kSubtarget &STI = MF.getSubtarget<M68kSubtarget>();
    M68kMachineFunctionInfo *MxFI = MF.getInfo<M68kMachineFunctionInfo>();

    unsigned GlobalBaseReg = MxFI->getGlobalBaseReg();

    // If we didn't need a GlobalBaseReg, don't insert code.
    if (GlobalBaseReg == 0)
      return false;

    // Insert the set of GlobalBaseReg into the first MBB of the function
    MachineBasicBlock &FirstMBB = MF.front();
    MachineBasicBlock::iterator MBBI = FirstMBB.begin();
    DebugLoc DL = FirstMBB.findDebugLoc(MBBI);
    const M68kInstrInfo *TII = STI.getInstrInfo();

    // Generate lea (__GLOBAL_OFFSET_TABLE_,%PC), %A5
    BuildMI(FirstMBB, MBBI, DL, TII->get(M68k::LEA32q), GlobalBaseReg)
        .addExternalSymbol("_GLOBAL_OFFSET_TABLE_", M68kII::MO_GOTPCREL);

    return true;
  }

  void getAnalysisUsage(AnalysisUsage &AU) const override {
    AU.setPreservesCFG();
    MachineFunctionPass::getAnalysisUsage(AU);
  }
};
char M68kGlobalBaseReg::ID = 0;
} // namespace

INITIALIZE_PASS(M68kGlobalBaseReg, DEBUG_TYPE, PASS_NAME, false, false)

FunctionPass *llvm::createM68kGlobalBaseRegPass() {
  return new M68kGlobalBaseReg();
}
