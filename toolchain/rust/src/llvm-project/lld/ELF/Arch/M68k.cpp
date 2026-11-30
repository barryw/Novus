//===- M68k.cpp -----------------------------------------------------------===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//

#include "Symbols.h"
#include "Target.h"
#include "llvm/BinaryFormat/ELF.h"
#include "llvm/Support/Endian.h"

using namespace llvm;
using namespace llvm::object;
using namespace llvm::support::endian;
using namespace llvm::ELF;
using namespace lld;
using namespace lld::elf;

namespace {
class M68k final : public TargetInfo {
public:
  M68k(Ctx &ctx) : TargetInfo(ctx) { trapInstr = {0x4a, 0xfc}; }
  RelExpr getRelExpr(RelType type, const Symbol &s,
                     const uint8_t *loc) const override;
  int64_t getImplicitAddend(const uint8_t *loc, RelType type) const override;
  void relocate(uint8_t *loc, const Relocation &rel,
                uint64_t val) const override;
};
} // namespace

RelExpr M68k::getRelExpr(RelType type, const Symbol &s,
                          const uint8_t *loc) const {
  switch (type) {
  case R_68K_PC32:
  case R_68K_PC16:
  case R_68K_PC8:
    return R_PC;
  default:
    return R_ABS;
  }
}

int64_t M68k::getImplicitAddend(const uint8_t *loc, RelType type) const {
  switch (type) {
  case R_68K_8:
  case R_68K_PC8:
    return static_cast<int8_t>(*loc);
  case R_68K_16:
  case R_68K_PC16:
    return static_cast<int16_t>(read16be(loc));
  case R_68K_32:
  case R_68K_PC32:
    return static_cast<int32_t>(read32be(loc));
  default:
    return TargetInfo::getImplicitAddend(loc, type);
  }
}

void M68k::relocate(uint8_t *loc, const Relocation &rel, uint64_t val) const {
  switch (rel.type) {
  case R_68K_8:
  case R_68K_PC8:
    checkIntUInt(ctx, loc, val, 8, rel);
    *loc = val;
    break;
  case R_68K_16:
  case R_68K_PC16:
    checkIntUInt(ctx, loc, val, 16, rel);
    write16be(loc, val);
    break;
  case R_68K_32:
  case R_68K_PC32:
    checkIntUInt(ctx, loc, val, 32, rel);
    write32be(loc, val);
    break;
  default:
    Err(ctx) << getErrorLoc(ctx, loc) << "unsupported M68k relocation " << rel.type;
  }
}

void elf::setM68kTargetInfo(Ctx &ctx) { ctx.target.reset(new M68k(ctx)); }
