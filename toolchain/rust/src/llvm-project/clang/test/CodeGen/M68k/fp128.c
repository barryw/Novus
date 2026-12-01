// RUN: %clang_cc1 -triple m68k-unknown-amigaos -target-cpu M68020 -emit-llvm %s -o - | FileCheck %s

// CHECK-LABEL: define{{.*}} fp128 @squareq(fp128{{.*}})
// CHECK: fmul fp128
__float128 squareq(__float128 x) { return x * x; }

// CHECK-LABEL: define{{.*}} fp128 @constantq()
// CHECK: ret fp128 2.000000e+00
__float128 constantq(void) { return 2.0Q; }
