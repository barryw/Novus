//===-- M68kSubtarget.h - Define Subtarget for the M68k ---------*- C++ -*-===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//
///
/// \file
/// This file declares the M68k specific subclass of TargetSubtargetInfo.
///
//===----------------------------------------------------------------------===//

#ifndef LLVM_LIB_TARGET_M68K_M68KSUBTARGET_H
#define LLVM_LIB_TARGET_M68K_M68KSUBTARGET_H

#include "M68kFrameLowering.h"
#include "M68kISelLowering.h"
#include "M68kInstrInfo.h"

#include "llvm/CodeGen/GlobalISel/CallLowering.h"
#include "llvm/CodeGen/GlobalISel/InstructionSelector.h"
#include "llvm/CodeGen/GlobalISel/LegalizerInfo.h"
#include "llvm/CodeGen/RegisterBankInfo.h"
#include "llvm/CodeGen/TargetSubtargetInfo.h"
#include "llvm/IR/DataLayout.h"
#include "llvm/MC/MCInstrItineraries.h"
#include "llvm/Support/Alignment.h"

#define GET_SUBTARGETINFO_HEADER
#include "M68kGenSubtargetInfo.inc"

extern bool M68kReserveGP;
extern bool M68kNoCpload;

namespace llvm {
class StringRef;

class M68kTargetMachine;

namespace M68k {
/// Code generation refinements that -m68k-tuning-off=<mask> switches off one
/// by one, to find which of them a miscompiled program depends on.
enum Tuning : unsigned {
  /// SUB whose result is unused becomes CMP.
  TuneCompareForSub = 1u << 0,
  /// ADD of -8..-1 feeding a zero or sign test becomes SUBQ.
  TuneSubForNegativeAdd = 1u << 1,
  /// MOVEM of one register becomes MOVE.
  TuneSingleMOVEM = 1u << 2,
  /// TST after an instruction that already set the flags is removed.
  TuneRedundantTST = 1u << 3,
  /// Stack adjustment folds into MOVEM predecrement or postincrement.
  TuneStackAdjustFold = 1u << 4,
  /// Zero-extending register copy is MOVEQ #0 plus a narrow MOVE.
  TuneZeroExtendRegisterCopy = 1u << 5,
  /// Zero-extending load is MOVEQ #0 plus a narrow MOVE.
  TuneZeroExtendMemoryLoad = 1u << 6,
  /// Stack adjustment beyond 8 bytes uses LEA.
  TuneStackAdjustLEA = 1u << 7,
  /// Test of one bit uses BTST.
  TuneSingleBitTest = 1u << 8,
  /// Branch on carry or overflow directly after checked arithmetic.
  TuneOverflowBranch = 1u << 9,
  /// Flag-preserving copy uses EXG.
  TuneCopyByEXG = 1u << 10,
  /// Copy between compare and branch moves above the compare.
  TuneCopyBeforeCompare = 1u << 11,
  /// Promoted boolean is tested with BTST or TST.
  TuneBooleanTest = 1u << 12,
  /// CMPI #1..8 of a dying register becomes SUBQ.
  TuneCompareBySUBQ = 1u << 13,
  /// Words and longs may be read and written at odd addresses.
  TuneMisalignedAccess = 1u << 14,
  /// Functions and loops prefer four-byte alignment.
  TuneCodeAlignment = 1u << 15,
  /// Index registers are scaled by 2, 4, or 8.
  TuneScaledIndex = 1u << 16,
  /// Loop and address optimizations see the real addressing modes.
  TuneAddressingLegality = 1u << 17,
  /// Flag-preserving copy goes through a free address register.
  TuneCopyByAddressRegister = 1u << 18,
  /// Load and store of a register that then dies is one memory-to-memory MOVE.
  TuneLoadStoreFold = 1u << 19,
};
bool tuningOff(Tuning Bit);
} // namespace M68k

class M68kSubtarget : public M68kGenSubtargetInfo {
  virtual void anchor();

protected:
  // These define which ISA is supported. Since each Motorola M68k ISA is
  // built on top of the previous one whenever an ISA is selected the previous
  // selected as well.
  enum SubtargetEnum { M00, M10, M20, M30, M40, M60 };
  SubtargetEnum SubtargetKind = M00;

  enum FPKindEnum { M881, M882 };
  std::optional<FPKindEnum> FPUKind;

  /// The system bus cannot perform CAS read-modify-write cycles.
  bool NoCAS = false;

  /// Opt-in inline FPU code generation for f32/f64 (see useInlineFPU()).
  bool InlineFPU = false;

  /// Check the task's stack bounds on function entry.
  bool StackCheck = false;

  std::bitset<M68k::NUM_TARGET_REGS> UserReservedRegister;

  InstrItineraryData InstrItins;

  /// Small section is used.
  bool UseSmallSection = true;

  const M68kTargetMachine &TM;

  M68kInstrInfo InstrInfo;
  M68kFrameLowering FrameLowering;
  M68kTargetLowering TLInfo;

  /// The minimum alignment known to hold of the stack frame on
  /// entry to the function and which must be maintained by every function.
  /// The 68k ABIs align the stack to two bytes; this backend keeps four so
  /// longword accesses stay aligned. Eight, the earlier value, held on no
  /// 68k system and padded the frame of every function that makes a call.
  unsigned stackAlignment = 4;

  Triple TargetTriple;

public:
  /// This constructor initializes the data members to match that
  /// of the specified triple.
  M68kSubtarget(const Triple &TT, StringRef CPU, StringRef FS,
                const M68kTargetMachine &_TM);

  ~M68kSubtarget() override;

  /// Parses features string setting specified subtarget options.  Definition
  /// of function is auto generated by tblgen.
  void ParseSubtargetFeatures(StringRef CPU, StringRef TuneCPU, StringRef FS);

  bool atLeastM68000() const { return SubtargetKind >= M00; }
  bool atLeastM68010() const { return SubtargetKind >= M10; }
  bool atLeastM68020() const { return SubtargetKind >= M20; }
  bool atLeastM68030() const { return SubtargetKind >= M30; }
  bool atLeastM68040() const { return SubtargetKind >= M40; }
  bool atLeastM68060() const { return SubtargetKind >= M60; }
  bool hasCAS() const { return atLeastM68020() && !NoCAS; }

  /// Floating point support
  bool hasFPU() const { return FPUKind.has_value(); }
  bool atLeastM68881() const { return hasFPU() && *FPUKind >= M881; }
  bool atLeastM68882() const { return hasFPU() && *FPUKind >= M882; }

  bool useStackCheck() const { return StackCheck; }

  /// Inline f32/f64 FPU code. The feature is ignored below 68040: only the
  /// 68040/68060 have the rounding-exact FSADD/FDADD family, plain FADD would
  /// double-round through extended precision.
  bool useInlineFPU() const {
    return InlineFPU && atLeastM68040() && atLeastM68882();
  }

  bool useSmallSection() const { return UseSmallSection; }

  const Triple &getTargetTriple() const { return TargetTriple; }

  bool isTargetELF() const { return TargetTriple.isOSBinFormatELF(); }

  /// Return true if the subtarget allows calls to immediate address.
  bool isLegalToCallImmediateAddr() const;

  bool isPositionIndependent() const;

  bool isRegisterReservedByUser(Register R) const override {
    assert(R < M68k::NUM_TARGET_REGS && "Register out of range");
    return UserReservedRegister[R];
  }

  /// Classify a global variable reference for the current subtarget according
  /// to how we should reference it in a non-pcrel context.
  unsigned char classifyLocalReference(const GlobalValue *GV) const;

  /// Classify a global variable reference for the current subtarget according
  /// to how we should reference it in a non-pcrel context.
  unsigned char classifyGlobalReference(const GlobalValue *GV,
                                        const Module &M) const;
  unsigned char classifyGlobalReference(const GlobalValue *GV) const;

  /// Classify a external variable reference for the current subtarget according
  /// to how we should reference it in a non-pcrel context.
  unsigned char classifyExternalReference(const Module &M) const;

  /// Classify a global function reference for the current subtarget.
  unsigned char classifyGlobalFunctionReference(const GlobalValue *GV,
                                                const Module &M) const;
  unsigned char
  classifyGlobalFunctionReference(const GlobalValue *GV) const override;

  /// Classify a blockaddress reference for the current subtarget according to
  /// how we should reference it in a non-pcrel context.
  unsigned char classifyBlockAddressReference() const;

  unsigned getJumpTableEncoding() const;

  /// TODO this must be controlled by options like -malign-int and -mshort
  Align getStackAlignment() const { return Align(stackAlignment); }

  /// getSlotSize - Stack slot size in bytes.
  unsigned getSlotSize() const { return 4; }

  M68kSubtarget &initializeSubtargetDependencies(StringRef CPU, Triple TT,
                                                 StringRef FS,
                                                 const M68kTargetMachine &TM);

  const M68kInstrInfo *getInstrInfo() const override { return &InstrInfo; }

  const M68kFrameLowering *getFrameLowering() const override {
    return &FrameLowering;
  }

  const M68kRegisterInfo *getRegisterInfo() const override {
    return &InstrInfo.getRegisterInfo();
  }

  const M68kTargetLowering *getTargetLowering() const override {
    return &TLInfo;
  }

  const InstrItineraryData *getInstrItineraryData() const override {
    return &InstrItins;
  }

protected:
  // SelectionDAGISel related APIs.
  std::unique_ptr<const SelectionDAGTargetInfo> TSInfo;

  // GlobalISel related APIs.
  std::unique_ptr<CallLowering> CallLoweringInfo;
  std::unique_ptr<InstructionSelector> InstSelector;
  std::unique_ptr<LegalizerInfo> Legalizer;
  std::unique_ptr<RegisterBankInfo> RegBankInfo;

public:
  const SelectionDAGTargetInfo *getSelectionDAGInfo() const override;
  const CallLowering *getCallLowering() const override;
  InstructionSelector *getInstructionSelector() const override;
  const LegalizerInfo *getLegalizerInfo() const override;
  const RegisterBankInfo *getRegBankInfo() const override;
};
} // namespace llvm

#endif // LLVM_LIB_TARGET_M68K_M68KSUBTARGET_H
