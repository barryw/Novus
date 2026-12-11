//===- llvm-amiga-hunk.cpp ------------------------------------------------===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//

#include "llvm/BinaryFormat/ELF.h"
#include "llvm/Demangle/Demangle.h"
#include "llvm/Object/ELFObjectFile.h"
#include "llvm/Object/ObjectFile.h"
#include "llvm/Support/Endian.h"
#include "llvm/Support/FileSystem.h"
#include "llvm/Support/Format.h"
#include "llvm/Support/MemoryBuffer.h"
#include "llvm/Support/raw_ostream.h"
#include <algorithm>
#include <cstdint>
#include <iterator>
#include <limits>
#include <string>
#include <system_error>
#include <utility>
#include <vector>

using namespace llvm;
using namespace llvm::object;
using namespace llvm::support::endian;
using namespace llvm::ELF;

static constexpr uint32_t HUNK_CODE = 0x3e9;
static constexpr uint32_t HUNK_DATA = 0x3ea;
static constexpr uint32_t HUNK_BSS = 0x3eb;
static constexpr uint32_t HUNK_RELOC32 = 0x3ec;
static constexpr uint32_t HUNK_SYMBOL = 0x3f0;
static constexpr uint32_t HUNK_END = 0x3f2;
static constexpr uint32_t HUNK_HEADER = 0x3f3;
// Hunk table flag: LoadSeg allocates the hunk with MEMF_CHIP.
static constexpr uint32_t HUNKF_CHIP = 1u << 30;

static void word(raw_ostream &out, uint32_t value) {
  uint8_t bytes[4];
  write32be(bytes, value);
  out.write(reinterpret_cast<const char *>(bytes), sizeof(bytes));
}

static int fail(const Twine &message) {
  errs() << "llvm-amiga-hunk: " << message << '\n';
  return 1;
}

int main(int argc, char **argv) {
  if (argc != 3)
    return fail("usage: llvm-amiga-hunk input.elf output.hunk");

  auto buffer = MemoryBuffer::getFile(argv[1]);
  if (!buffer)
    return fail(buffer.getError().message());
  auto object = ObjectFile::createObjectFile((*buffer)->getMemBufferRef());
  if (!object)
    return fail(toString(object.takeError()));
  auto *elf = dyn_cast<ELF32BEObjectFile>(object->get());
  if (!elf)
    return fail("input must be big-endian ELF32");
  const ELFFile<ELF32BE> &file = elf->getELFFile();
  const auto &header = file.getHeader();
  if (header.e_machine != EM_68K || header.e_type != ET_EXEC)
    return fail("input must be a linked M68k ELF executable");

  auto headers = file.program_headers();
  if (!headers)
    return fail(toString(headers.takeError()));
  auto sections = file.sections();
  if (!sections)
    return fail(toString(sections.takeError()));
  // Chip memory data: the `.chip` output section, which amiga.ld puts in a
  // load segment of its own. It becomes a data hunk that LoadSeg allocates
  // in chip RAM.
  // Over-aligned data: the `.aligned` output section, where amiga-link moves
  // every input section that needs more than the eight-byte alignment of a
  // Hunk allocation. It becomes a data hunk with room to move that the
  // startup code moves to its alignment.
  const ELF32BE::Shdr *chip = nullptr;
  const ELF32BE::Shdr *aligned = nullptr;
  for (const auto &section : *sections) {
    auto name = file.getSectionName(section);
    if (!name)
      return fail(toString(name.takeError()));
    if (!(section.sh_flags & SHF_ALLOC) || !section.sh_size)
      continue;
    if (*name == ".chip")
      chip = &section;
    else if (*name == ".aligned")
      aligned = &section;
  }
  std::vector<const ELF32BE::Phdr *> loads;
  const ELF32BE::Phdr *chipLoad = nullptr;
  const ELF32BE::Phdr *alignedLoad = nullptr;
  for (const auto &ph : *headers) {
    if (ph.p_type != PT_LOAD || !ph.p_memsz)
      continue;
    if (ph.p_filesz > ph.p_memsz)
      return fail("load segment file size exceeds memory size");
    if (chip && ph.p_vaddr == chip->sh_addr)
      chipLoad = &ph;
    else if (aligned && ph.p_vaddr == aligned->sh_addr)
      alignedLoad = &ph;
    else
      loads.push_back(&ph);
  }
  if (chip && (!chipLoad || chip->sh_type != SHT_PROGBITS ||
               chipLoad->p_memsz != chip->sh_size ||
               chipLoad->p_filesz != chip->sh_size))
    return fail("chip data must be the only section of a load segment");
  if (chip && chip->sh_addralign > 8)
    return fail("chip data cannot be aligned beyond eight bytes");
  if (aligned && (!alignedLoad || alignedLoad->p_memsz != aligned->sh_size))
    return fail("over-aligned data must be the only section of a load segment");
  if (aligned && (aligned->sh_flags & SHF_EXECINSTR))
    return fail("code cannot be aligned beyond eight bytes");
  if (loads.size() != 1)
    return fail("expected one load segment of at most 64 MiB");
  const auto &load = *loads.front();
  const uint64_t base = load.p_vaddr;
  const uint64_t end = base + uint64_t(load.p_memsz);
  if (end - base > 64 * 1024 * 1024)
    return fail("expected one load segment of at most 64 MiB");
  if (header.e_entry != base)
    return fail("entry point must start at first byte of load image");

  const StringRef input = (*buffer)->getBuffer();
  const uint64_t fileCodeSize = (uint64_t(load.p_filesz) + 3) & ~uint64_t(3);
  const uint64_t totalSize = (end - base + 3) & ~uint64_t(3);
  if (!fileCodeSize || fileCodeSize > totalSize)
    return fail("load segment file size exceeds aligned memory size");
  std::vector<uint8_t> image(totalSize, 0);
  if (uint64_t(load.p_offset) + uint64_t(load.p_filesz) > input.size())
    return fail("load segment extends past input file");
  std::copy_n(reinterpret_cast<const uint8_t *>(input.data()) + load.p_offset,
              load.p_filesz, image.data());

  // A load segment that becomes a hunk of its own.
  struct Segment {
    uint64_t base = 0;
    uint64_t end = 0;
    std::vector<uint8_t> image;
    // An address one past the end still names the segment.
    bool contains(int64_t address) const {
      return !image.empty() && address >= int64_t(base) && address <= int64_t(end);
    }
    bool holds(uint64_t address, unsigned width) const {
      return !image.empty() && address >= base && address + width <= end;
    }
  };
  auto readSegment = [&](const ELF32BE::Phdr *ph, const Twine &what,
                         Segment &segment) -> std::string {
    if (!ph)
      return "";
    segment.base = ph->p_vaddr;
    segment.end = segment.base + uint64_t(ph->p_memsz);
    if (segment.end - segment.base > 64 * 1024 * 1024)
      return (what + " exceeds 64 MiB").str();
    // An address one past the end of either must not name the other.
    if (segment.base <= end && base <= segment.end)
      return (what + " must not adjoin the load image").str();
    if (uint64_t(ph->p_offset) + uint64_t(ph->p_filesz) > input.size())
      return (what + " extends past input file").str();
    segment.image.assign((uint64_t(ph->p_memsz) + 3) & ~uint64_t(3), 0);
    std::copy_n(reinterpret_cast<const uint8_t *>(input.data()) + ph->p_offset,
                ph->p_filesz, segment.image.data());
    return "";
  };
  Segment chipData;
  Segment alignedData;
  if (auto error = readSegment(chipLoad, "chip data", chipData); !error.empty())
    return fail(error);
  if (auto error = readSegment(alignedLoad, "over-aligned data", alignedData); !error.empty())
    return fail(error);
  if (chipLoad && alignedLoad && chipData.base <= alignedData.end &&
      alignedData.base <= chipData.end)
    return fail("chip data must not adjoin over-aligned data");

  // LoadSeg aligns each hunk to eight bytes. Only the over-aligned hunk may
  // need more: it gets room to move, and the startup code moves it.
  for (const auto &section : *sections) {
    if (!(section.sh_flags & SHF_ALLOC) || &section == chip ||
        &section == aligned || section.sh_addralign <= 8)
      continue;
    auto name = file.getSectionName(section);
    if (!name)
      return fail(toString(name.takeError()));
    return fail(Twine(*name) + " needs " + Twine(uint64_t(section.sh_addralign)) +
                "-byte alignment; amiga-link moves such data to .aligned, "
                "and code cannot be aligned beyond eight bytes");
  }
  const uint64_t alignment = aligned ? std::max<uint64_t>(aligned->sh_addralign, 8) : 8;
  if (alignment & (alignment - 1))
    return fail("unsupported static alignment");
  const bool moveAligned = alignment > 8;
  uint64_t metadataAddress = 0;
  if (moveAligned) {
    for (const SymbolRef &symbol : elf->symbols()) {
      auto name = symbol.getName();
      if (!name)
        return fail(toString(name.takeError()));
      if (*name != "__amiga_rebase_metadata")
        continue;
      auto address = symbol.getAddress();
      if (!address)
        return fail(toString(address.takeError()));
      metadataAddress = *address;
      break;
    }
    if (metadataAddress < base || metadataAddress + 28 > base + fileCodeSize ||
        (metadataAddress - base) % 4 != 0)
      return fail("startup alignment metadata missing from load image");
  }
  bool splitBss = fileCodeSize < totalSize;
  for (const auto &section : *sections) {
    if (section.sh_type != SHT_RELA ||
        section.sh_info >= sections->size() ||
        !((*sections)[section.sh_info].sh_flags & SHF_ALLOC))
      continue;
    auto relas = file.relas(section);
    if (!relas)
      return fail(toString(relas.takeError()));
    for (const auto &rel : *relas) {
      const uint32_t type = rel.getType(false);
      const unsigned width = type == R_68K_PC8 ? 1 :
                             type == R_68K_PC16 ? 2 :
                             type == R_68K_PC32 ? 4 : 0;
      if (!width)
        continue;
      const uint64_t address = rel.r_offset;
      if (address < base || address + width > base + fileCodeSize)
        return fail("PC-relative relocation outside load image");
      const uint8_t *site = image.data() + address - base;
      const int64_t displacement = width == 1 ? int8_t(*site) :
                                   width == 2 ? int16_t(read16be(site)) :
                                                int32_t(read32be(site));
      const int64_t target = int64_t(address) + displacement;
      if (chipData.contains(target))
        return fail("chip data is in a hunk of its own and cannot be addressed PC-relative");
      if (alignedData.contains(target))
        return fail("over-aligned data is in a hunk of its own and cannot be addressed PC-relative");
      // Separate Hunk allocations cannot preserve a linked PC displacement into BSS.
      if (target >= int64_t(base + fileCodeSize) && target <= int64_t(end))
        splitBss = false;
    }
  }
  // Stack report: every stack-checked function passes the stack it needs to
  // __amiga_stack_probe, so the call sites give the frame sizes.
  uint64_t probeAddress = 0;
  uint64_t mainStack = 0;
  for (const ELFSymbolRef symbol : elf->symbols()) {
    auto name = symbol.getName();
    if (!name)
      return fail(toString(name.takeError()));
    if (*name == "__amiga_stack_probe") {
      auto address = symbol.getAddress();
      if (!address)
        return fail(toString(address.takeError()));
      probeAddress = *address;
    } else if (*name == "STACK_SIZE") {
      auto value = symbol.getValue();
      if (!value)
        return fail(toString(value.takeError()));
      mainStack = *value;
    }
  }
  // The function containing an address in the load image.
  auto functionAt = [&](uint64_t address) -> Expected<std::string> {
    uint64_t best = 0;
    std::string found = "?";
    for (const SymbolRef &symbol : elf->symbols()) {
      auto type = symbol.getType();
      if (!type)
        return type.takeError();
      auto start = symbol.getAddress();
      if (!start)
        return start.takeError();
      if (*type != SymbolRef::ST_Function || *start > address || *start < best)
        continue;
      auto name = symbol.getName();
      if (!name)
        return name.takeError();
      best = *start;
      found = demangle(*name);
    }
    return found;
  };
  std::vector<std::pair<uint32_t, uint64_t>> frames;
  const uint64_t codeSize = splitBss ? fileCodeSize : totalSize;
  const uint32_t bssWords = (totalSize - codeSize) / 4;
  image.resize(codeSize);
  // The startup code moves this many bytes up to the alignment, into room
  // of alignment - 8 bytes after them: LoadSeg aligns hunks to eight.
  const uint64_t alignedSize = alignedData.image.size();
  alignedData.image.resize(alignedSize + (alignment - 8), 0);
  const uint32_t alignedWords = alignedData.image.size() / 4;
  const uint32_t chipWords = chipData.image.size() / 4;
  const unsigned alignedHunk = bssWords ? 2 : 1;
  const unsigned chipHunk = alignedHunk + (alignedWords ? 1 : 0);
  const unsigned hunkCount = chipHunk + (chipWords ? 1 : 0);
  // Absolute addresses by the hunk that holds them (the load image or the
  // over-aligned data) and the hunk they point into.
  std::vector<uint32_t> relocations[2][4];
  // Those that point into the over-aligned data, which the startup code moves.
  std::vector<uint32_t> rebaseSites[2];
  for (const auto &section : *sections) {
    if (section.sh_type != SHT_RELA && section.sh_type != SHT_REL)
      continue;
    if (section.sh_info >= sections->size())
      return fail("relocation section has invalid target");
    if (!((*sections)[section.sh_info].sh_flags & SHF_ALLOC))
      continue;
    if (section.sh_type == SHT_REL)
      return fail("REL relocations are unsupported; use LLVM RELA objects");
    if (section.sh_link >= sections->size())
      return fail("relocation section has invalid symbol table");
    auto symbols = file.symbols(&(*sections)[section.sh_link]);
    if (!symbols)
      return fail(toString(symbols.takeError()));
    auto relas = file.relas(section);
    if (!relas)
      return fail(toString(relas.takeError()));
    for (const auto &rel : *relas) {
      const uint32_t type = rel.getType(false);
      if (type == R_68K_NONE)
        continue;
      const uint32_t symbolIndex = rel.getSymbol(false);
      if (symbolIndex >= symbols->size())
        return fail("relocation references invalid symbol");
      const auto &symbol = (*symbols)[symbolIndex];
      if (symbol.isUndefined())
        return fail("relocation references undefined symbol");
      if (symbol.isAbsolute()) {
        if (type == R_68K_32 || type == R_68K_16 || type == R_68K_8)
          continue;
        return fail("PC-relative relocation to absolute symbol is unsupported");
      }
      if (type == R_68K_PC32 || type == R_68K_PC16 || type == R_68K_PC8)
        continue;
      if (type != R_68K_32)
        return fail(Twine("unsupported runtime relocation ") + Twine(type));
      const uint64_t address = rel.r_offset;
      if (chipData.holds(address, 1))
        return fail("chip data cannot hold addresses");
      const bool inAligned = alignedData.holds(address, 1);
      std::vector<uint8_t> &holder = inAligned ? alignedData.image : image;
      const uint64_t holderBase = inAligned ? alignedData.base : base;
      const uint64_t holderSize = inAligned ? alignedSize : codeSize;
      if (address < holderBase || address + 4 > holderBase + holderSize ||
          (address - holderBase) % 2 != 0)
        return fail("absolute relocation outside aligned load image");
      const uint32_t offset = address - holderBase;
      const uint64_t target = read32be(holder.data() + offset);
      // AmigaDOS places the first segment's BPTR immediately before _start.
      const bool segmentHeader = target == uint32_t(base - 4) &&
                                 symbol.st_value == base &&
                                 rel.r_addend == -4;
      const bool chipTarget = chipData.contains(target);
      const bool alignedTarget = alignedData.contains(target);
      if (!segmentHeader && !chipTarget && !alignedTarget && (target < base || target > end))
        return fail(Twine("absolute relocation target outside load image: site=") +
                    Twine(address) + " target=" + Twine(target) +
                    " base=" + Twine(base) + " end=" + Twine(end));
      // move.l #need,-(sp); jsr __amiga_stack_probe
      if (!inAligned && probeAddress && target == probeAddress && offset >= 8 &&
          read16be(image.data() + offset - 8) == 0x2f3c &&
          read16be(image.data() + offset - 2) == 0x4eb9)
        frames.emplace_back(read32be(image.data() + offset - 6), address);
      const unsigned targetHunk = chipTarget ? chipHunk : alignedTarget ? alignedHunk :
                                  bssWords && target >= base + codeSize;
      const uint64_t targetBase = chipTarget ? chipData.base : alignedTarget ? alignedData.base :
                                  base + (targetHunk ? codeSize : 0);
      write32be(holder.data() + offset, target - targetBase);
      relocations[inAligned][targetHunk].push_back(offset);
      if (alignedTarget && moveAligned)
        rebaseSites[inAligned].push_back(offset);
    }
  }
  std::sort(frames.rbegin(), frames.rend());
  if (mainStack && !frames.empty() && frames[0].first >= mainStack) {
    auto name = functionAt(frames[0].second);
    if (!name)
      return fail(toString(name.takeError()));
    return fail(Twine("`") + *name + "` needs " + Twine(frames[0].first) +
                " bytes of stack and the main stack is " + Twine(mainStack) +
                " bytes; raise it with the link argument --stack=BYTES or "
                "move the data to the heap");
  }
  if (moveAligned) {
    // Startup metadata, read by crt0: the alignment, the over-aligned hunk
    // (LoadSeg relocates the offset), the bytes to move, and the table of
    // addresses to correct: first those in the load image, then those in
    // the over-aligned data, as offsets from the start of each.
    const uint64_t tableOffset = image.size();
    const uint64_t outputSize = tableOffset + (rebaseSites[0].size() + rebaseSites[1].size()) * 4;
    if (outputSize > 64 * 1024 * 1024)
      return fail("load image and its alignment table exceed 64 MiB");
    image.resize(outputSize);
    uint64_t entry = tableOffset;
    for (auto &sites : rebaseSites) {
      std::sort(sites.begin(), sites.end());
      for (uint32_t site : sites) {
        write32be(image.data() + entry, site);
        entry += 4;
      }
    }
    const uint32_t metadataOffset = metadataAddress - base;
    uint8_t *metadata = image.data() + metadataOffset;
    write32be(metadata, alignment);
    write32be(metadata + 4, 0);
    relocations[0][alignedHunk].push_back(metadataOffset + 4);
    write32be(metadata + 8, alignedSize);
    write32be(metadata + 12, tableOffset);
    write32be(metadata + 16, rebaseSites[0].size());
    write32be(metadata + 20, rebaseSites[1].size());
  }
  for (auto &holder : relocations) {
    std::vector<uint32_t> allSites;
    for (auto &group : holder) {
      std::sort(group.begin(), group.end());
      allSites.insert(allSites.end(), group.begin(), group.end());
    }
    std::sort(allSites.begin(), allSites.end());
    if (std::adjacent_find(allSites.begin(), allSites.end()) != allSites.end())
      return fail("duplicate absolute relocation");
  }
  const uint32_t codeWords = image.size() / 4;

  std::error_code error;
  raw_fd_ostream out(argv[2], error, sys::fs::OF_None);
  if (error)
    return fail(error.message());
  auto hunkTable = [&](raw_ostream &stream) {
    word(stream, HUNK_HEADER);
    word(stream, 0);
    word(stream, hunkCount);
    word(stream, 0);
    word(stream, hunkCount - 1);
    word(stream, codeWords);
    if (bssWords)
      word(stream, bssWords);
    if (alignedWords)
      word(stream, alignedWords);
    if (chipWords)
      word(stream, chipWords | HUNKF_CHIP);
  };
  auto writeRelocations = [&](const std::vector<uint32_t> (&groups)[4]) {
    if (std::all_of(std::begin(groups), std::end(groups),
                    [](const auto &sites) { return sites.empty(); }))
      return;
    word(out, HUNK_RELOC32);
    for (unsigned targetHunk = 0; targetHunk != 4; ++targetHunk) {
      const auto &sites = groups[targetHunk];
      // Multiple groups for one target are valid; keep counts small for DOS loaders.
      for (size_t start = 0; start < sites.size(); start += 0x7fff) {
        const size_t count = std::min<size_t>(0x7fff, sites.size() - start);
        word(out, count);
        word(out, targetHunk);
        for (size_t index = start; index < start + count; ++index)
          word(out, sites[index]);
      }
    }
    word(out, 0);
  };
  hunkTable(out);
  word(out, HUNK_CODE);
  word(out, codeWords);
  out.write(reinterpret_cast<const char *>(image.data()), image.size());
  writeRelocations(relocations[0]);
  word(out, HUNK_END);
  if (bssWords) {
    word(out, HUNK_BSS);
    word(out, bssWords);
    word(out, HUNK_END);
  }
  if (alignedWords) {
    word(out, HUNK_DATA);
    word(out, alignedWords);
    out.write(reinterpret_cast<const char *>(alignedData.image.data()), alignedData.image.size());
    writeRelocations(relocations[1]);
    word(out, HUNK_END);
  }
  if (chipWords) {
    word(out, HUNK_DATA);
    word(out, chipWords);
    out.write(reinterpret_cast<const char *>(chipData.image.data()), chipData.image.size());
    word(out, HUNK_END);
  }
  out.close();
  if (out.has_error())
    return fail("failed to write Hunk output");

  std::vector<std::pair<uint32_t, std::string>> functionSymbols[4];
  for (const SymbolRef &symbol : elf->symbols()) {
    auto type = symbol.getType();
    if (!type)
      return fail(toString(type.takeError()));
    if (*type != SymbolRef::ST_Function)
      continue;
    auto address = symbol.getAddress();
    if (!address)
      return fail(toString(address.takeError()));
    if (*address < base || *address >= end)
      continue;
    auto name = symbol.getName();
    if (!name)
      return fail(toString(name.takeError()));
    const unsigned hunk = bssWords && *address >= base + codeSize;
    functionSymbols[hunk].emplace_back(*address - base - (hunk ? codeSize : 0), name->str());
  }

  raw_fd_ostream stackOut(std::string(argv[2]) + ".stack", error);
  if (error)
    return fail(error.message());
  stackOut << "main stack: " << mainStack << " bytes\n";
  if (frames.empty())
    stackOut << "no stack-checked functions (built with -stack-check)\n";
  else
    stackOut << "largest stack frames of " << frames.size()
             << " checked functions (bytes, function):\n";
  for (size_t i = 0; i != std::min<size_t>(frames.size(), 20); ++i) {
    auto name = functionAt(frames[i].second);
    if (!name)
      return fail(toString(name.takeError()));
    stackOut << format("%8u  ", frames[i].first) << *name << '\n';
  }
  stackOut.close();
  if (stackOut.has_error())
    return fail("failed to write stack report");

  const std::string symbolPath = std::string(argv[2]) + ".sym";
  raw_fd_ostream symbolsOut(symbolPath, error, sys::fs::OF_None);
  if (error)
    return fail(error.message());
  hunkTable(symbolsOut);
  for (unsigned hunk = 0; hunk != hunkCount; ++hunk) {
    const std::vector<uint8_t> *data = !hunk ? &image :
                                       chipWords && hunk == chipHunk ? &chipData.image :
                                       alignedWords && hunk == alignedHunk ? &alignedData.image :
                                       nullptr;
    word(symbolsOut, !hunk ? HUNK_CODE : data ? HUNK_DATA : HUNK_BSS);
    word(symbolsOut, data ? data->size() / 4 : bssWords);
    if (data)
      symbolsOut.write(reinterpret_cast<const char *>(data->data()), data->size());
    word(symbolsOut, HUNK_SYMBOL);
    for (const auto &[offset, name] : functionSymbols[hunk]) {
      const uint32_t words = (name.size() + 3) / 4;
      word(symbolsOut, words);
      symbolsOut.write(name.data(), name.size());
      for (unsigned padding = name.size(); padding < words * 4; ++padding)
        symbolsOut.write("\0", 1);
      word(symbolsOut, offset);
    }
    word(symbolsOut, 0);
    word(symbolsOut, HUNK_END);
  }
  symbolsOut.close();
  if (symbolsOut.has_error())
    return fail("failed to write symbol file");
  return 0;
}
