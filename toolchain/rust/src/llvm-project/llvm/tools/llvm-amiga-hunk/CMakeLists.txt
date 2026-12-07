set(LLVM_LINK_COMPONENTS
  Demangle
  Object
  Support
  )

add_llvm_tool(llvm-amiga-hunk
  llvm-amiga-hunk.cpp
  )
