set(LLVM_LINK_COMPONENTS
  Object
  Support
  )

add_llvm_tool(llvm-amiga-hunk
  llvm-amiga-hunk.cpp
  )
