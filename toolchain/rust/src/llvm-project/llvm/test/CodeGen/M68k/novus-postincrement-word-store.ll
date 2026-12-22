; RUN: llc -mtriple=m68k-unknown-none -mcpu=M68020 -O2 %s -o - | FileCheck %s
; RUN: llc -mtriple=m68k-unknown-none -mcpu=M68000 -O2 %s -o - | FileCheck %s

; A volatile word store followed by a two-byte pointer increment must use
; MOVE.W (An)+, with the updated address available to the next iteration.
define void @volatile_words(ptr %dst, i16 %value, i32 %count) {
; CHECK-LABEL: volatile_words:
; CHECK: move.w (10,%sp), [[VALUE:%d[0-7]]]
; CHECK: move.w [[VALUE]], (%a0)+
; CHECK-NEXT: subq.l #1, {{%d[0-7]}}
entry:
  %empty = icmp eq i32 %count, 0
  br i1 %empty, label %exit, label %loop

loop:
  %ptr = phi ptr [ %dst, %entry ], [ %next, %loop ]
  %remaining = phi i32 [ %count, %entry ], [ %left, %loop ]
  store volatile i16 %value, ptr %ptr, align 2
  %next = getelementptr i16, ptr %ptr, i32 1
  %left = add i32 %remaining, -1
  %done = icmp eq i32 %left, 0
  br i1 %done, label %exit, label %loop

exit:
  ret void
}

define ptr @store_then_return(ptr %dst, i16 %value) {
; CHECK-LABEL: store_then_return:
; CHECK: move.w {{.*}}, (%a0)+
; CHECK-NOT: add{{.*}}#2
  store volatile i16 %value, ptr %dst, align 2
  %next = getelementptr i16, ptr %dst, i32 1
  ret ptr %next
}

; A computed base still needs a postincrement store, with the address
; materialized into an address register before selection.
define ptr @computed_word_store(ptr %holder, i32 %index, i16 %value) {
; CHECK-LABEL: computed_word_store:
; CHECK: move.w {{.*}}, (%a0)+
entry:
  %base = load ptr, ptr %holder, align 2
  %large = shl i32 %index, 5
  %small = shl i32 %index, 2
  %offset = sub i32 %large, %small
  %address = getelementptr i8, ptr %base, i32 %offset
  store i16 %value, ptr %address, align 2
  %next = getelementptr i8, ptr %address, i32 2
  ret ptr %next
}

; Loop strength reduction must keep the pointer recurrence instead of
; rebuilding an indexed address for each volatile store.
define void @nested_words(ptr %dst) {
; CHECK-LABEL: nested_words:
; CHECK: move.w {{.*}}, (%a0)+
; CHECK-NOT: (0,%a0,
entry:
  br label %row

row:
  %row_index = phi i32 [ 0, %entry ], [ %next_row, %row_end ]
  %row_ptr = phi ptr [ %dst, %entry ], [ %next_ptr, %row_end ]
  br label %bar

bar:
  %bar_index = phi i16 [ 0, %row ], [ %next_bar, %bar_end ]
  %bar_ptr = phi ptr [ %row_ptr, %row ], [ %next_ptr, %bar_end ]
  %pixel = mul i16 %bar_index, 257
  br label %word

word:
  %word_index = phi i32 [ 0, %bar ], [ %next_word, %word ]
  %word_ptr = phi ptr [ %bar_ptr, %bar ], [ %next_ptr, %word ]
  store volatile i16 %pixel, ptr %word_ptr, align 2
  %next_ptr = getelementptr i16, ptr %word_ptr, i32 1
  %next_word = add i32 %word_index, 1
  %more_words = icmp ne i32 %next_word, 45
  br i1 %more_words, label %word, label %bar_end

bar_end:
  %next_bar = add i16 %bar_index, 1
  %more_bars = icmp ne i16 %next_bar, 8
  br i1 %more_bars, label %bar, label %row_end

row_end:
  %next_row = add i32 %row_index, 1
  %more_rows = icmp ne i32 %next_row, 480
  br i1 %more_rows, label %row, label %exit

exit:
  ret void
}
