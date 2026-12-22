//===-- M68kCallingConv.h - M68k Custom CC Routines -------------*- C++ -*-===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//
///
/// \file
/// This file contains the custom routines for the M68k Calling Convention
/// that aren't done by tablegen.
///
//===----------------------------------------------------------------------===//

#ifndef LLVM_LIB_TARGET_M68K_M68KCALLINGCONV_H
#define LLVM_LIB_TARGET_M68K_M68KCALLINGCONV_H

#include "MCTargetDesc/M68kMCTargetDesc.h"

#include "llvm/CodeGen/CallingConvLower.h"
#include "llvm/IR/CallingConv.h"
#include "llvm/IR/Function.h"

namespace llvm {

/// Custom state to propagate llvm type info to register CC assigner
struct M68kCCState : public CCState {
  ArrayRef<Type *> ArgTypeList;

  M68kCCState(ArrayRef<Type *> ArgTypes, CallingConv::ID CC, bool IsVarArg,
              MachineFunction &MF, SmallVectorImpl<CCValAssign> &Locs,
              LLVMContext &C)
      : CCState(CC, IsVarArg, MF, Locs, C), ArgTypeList(ArgTypes) {}
};

/// NOTE this function is used to select registers for formal arguments and call
/// FIXME: Handling on pointer arguments is not complete
inline bool CC_M68k_Any_AssignToReg(unsigned &ValNo, MVT &ValVT, MVT &LocVT,
                                    CCValAssign::LocInfo &LocInfo,
                                    ISD::ArgFlagsTy &ArgFlags, CCState &State) {
  const M68kCCState &CCInfo = static_cast<M68kCCState &>(State);

  static const MCPhysReg DataRegList[] = {M68k::D0, M68k::D1, M68k::A0,
                                          M68k::A1};

  // Address registers have %a register priority
  static const MCPhysReg AddrRegList[] = {
      M68k::A0, M68k::A1, M68k::A2, M68k::D0, M68k::D1,
  };

  const auto &ArgTypes = CCInfo.ArgTypeList;
  auto I = ArgTypes.begin(), End = ArgTypes.end();
  int No = ValNo;
  while (No > 0 && I != End) {
    No -= (*I)->isIntegerTy(64) ? 2 : 1;
    ++I;
  }

  bool IsPtr = I != End && (*I)->isPointerTy();

  unsigned Reg =
      IsPtr ? State.AllocateReg(AddrRegList) : State.AllocateReg(DataRegList);

  if (Reg) {
    State.addLoc(CCValAssign::getReg(ValNo, ValVT, Reg, LocVT, LocInfo));
    return true;
  }

  return false;
}

/// Fixed register slots let SDK macros name sparse callback arguments without
/// assembly glue or a calling convention for every P96 hook signature.
inline bool CC_M68k_AmigaRegisterSlot(unsigned ValNo, unsigned Slot,
                                     MVT ValVT, MVT LocVT,
                                     CCValAssign::LocInfo LocInfo,
                                     CCState &State) {
  static const MCPhysReg Regs[] = {
      M68k::D0, M68k::D1, M68k::D2, M68k::D3, M68k::D4,
      M68k::D5, M68k::D6, M68k::D7, M68k::A0, M68k::A1,
      M68k::A2, M68k::A3, M68k::A4, M68k::A5,
  };
  if (Slot >= sizeof(Regs) / sizeof(Regs[0]))
    return false;
  unsigned Reg = State.AllocateReg(Regs[Slot]);
  if (!Reg)
    return false;
  State.addLoc(CCValAssign::getReg(ValNo, ValVT, Reg, LocVT, LocInfo));
  return true;
}

inline bool CC_M68k_AmigaRegFrame(unsigned &ValNo, MVT &ValVT,
                                 MVT &LocVT, CCValAssign::LocInfo &LocInfo,
                                 ISD::ArgFlagsTy &ArgFlags, CCState &State) {
  return CC_M68k_AmigaRegisterSlot(ValNo, ValNo, ValVT, LocVT, LocInfo,
                                   State);
}

/// First slot is the library base in A6; remaining slots match regframe.
inline bool CC_M68k_AmigaVector(unsigned &ValNo, MVT &ValVT,
                               MVT &LocVT, CCValAssign::LocInfo &LocInfo,
                               ISD::ArgFlagsTy &ArgFlags, CCState &State) {
  if (ValNo == 0) {
    unsigned Reg = State.AllocateReg(M68k::A6);
    if (!Reg)
      return false;
    State.addLoc(CCValAssign::getReg(ValNo, ValVT, Reg, LocVT, LocInfo));
    return true;
  }
  return CC_M68k_AmigaRegisterSlot(ValNo, ValNo - 1, ValVT, LocVT, LocInfo,
                                   State);
}

/// f64 return value (C convention): high word in D0, low word in D1, the same
/// registers the soft-float ABI uses for the i64 bit pattern. Recorded as two
/// custom locations for one value, see M68kTargetLowering::LowerReturn.
inline bool RetCC_M68k_F64(unsigned &ValNo, MVT &ValVT, MVT &LocVT,
                           CCValAssign::LocInfo &LocInfo,
                           ISD::ArgFlagsTy &ArgFlags, CCState &State) {
  if (State.isAllocated(M68k::D0) || State.isAllocated(M68k::D1))
    return false;
  State.AllocateReg(M68k::D0);
  State.AllocateReg(M68k::D1);
  State.addLoc(CCValAssign::getCustomReg(ValNo, ValVT, M68k::D0, MVT::i32,
                                         CCValAssign::BCvt));
  State.addLoc(CCValAssign::getCustomReg(ValNo, ValVT, M68k::D1, MVT::i32,
                                         CCValAssign::BCvt));
  return true;
}

} // namespace llvm

#endif // LLVM_LIB_TARGET_M68K_M68KCALLINGCONV_H
