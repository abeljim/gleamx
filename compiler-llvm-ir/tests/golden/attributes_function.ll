; ModuleID = 'attributes_function'
source_filename = "attributes_function"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

; Function Attrs: alignstack(16)
declare void @f_alignstack() #0

; Function Attrs: alwaysinline
declare void @f_alwaysinline() #1

; Function Attrs: cold
declare void @f_cold() #2

; Function Attrs: convergent
declare void @f_convergent() #3

; Function Attrs: disable_sanitizer_instrumentation
declare void @f_disable_sanitizer_instrumentation() #4

; Function Attrs: fn_ret_thunk_extern
declare void @f_fn_ret_thunk_extern() #5

; Function Attrs: hot
declare void @f_hot() #6

; Function Attrs: inlinehint
declare void @f_inlinehint() #7

; Function Attrs: memory(none)
declare void @f_memory_none() #8

; Function Attrs: memory(argmem: readwrite)
declare void @f_memory_argmem_readwrite() #9

; Function Attrs: memory(inaccessiblemem: write)
declare void @f_memory_inaccessible_write() #10

; Function Attrs: memory(argmem: read, inaccessiblemem: readwrite)
declare void @f_memory_argmem_inaccessible() #11

; Function Attrs: minsize
declare void @f_minsize() #12

; Function Attrs: naked
declare void @f_naked() #13

; Function Attrs: nobuiltin
declare void @f_nobuiltin() #14

; Function Attrs: nocallback
declare void @f_nocallback() #15

; Function Attrs: nodivergencesource
declare void @f_nodivergencesource() #16

; Function Attrs: noduplicate
declare void @f_noduplicate() #17

; Function Attrs: nofree
declare void @f_nofree() #18

; Function Attrs: noimplicitfloat
declare void @f_noimplicitfloat() #19

; Function Attrs: noinline
declare void @f_noinline() #20

; Function Attrs: nomerge
declare void @f_nomerge() #21

; Function Attrs: nonlazybind
declare void @f_nonlazybind() #22

; Function Attrs: noprofile
declare void @f_noprofile() #23

; Function Attrs: skipprofile
declare void @f_skipprofile() #24

; Function Attrs: noredzone
declare void @f_noredzone() #25

; Function Attrs: noreturn
declare void @f_noreturn() #26

; Function Attrs: norecurse
declare void @f_norecurse() #27

; Function Attrs: willreturn
declare void @f_willreturn() #28

; Function Attrs: nosync
declare void @f_nosync() #29

; Function Attrs: nounwind
declare void @f_nounwind() #30

; Function Attrs: nosanitize_bounds
declare void @f_nosanitize_bounds() #31

; Function Attrs: nosanitize_coverage
declare void @f_nosanitize_coverage() #32

; Function Attrs: null_pointer_is_valid
declare void @f_null_pointer_is_valid() #33

; Function Attrs: optdebug
declare void @f_optdebug() #34

; Function Attrs: optforfuzzing
declare void @f_optforfuzzing() #35

; Function Attrs: optsize
declare void @f_optsize() #36

; Function Attrs: returns_twice
declare void @f_returns_twice() #37

; Function Attrs: safestack
declare void @f_safestack() #38

; Function Attrs: sanitize_address
declare void @f_sanitize_address() #39

; Function Attrs: sanitize_memory
declare void @f_sanitize_memory() #40

; Function Attrs: sanitize_thread
declare void @f_sanitize_thread() #41

; Function Attrs: sanitize_hwaddress
declare void @f_sanitize_hwaddress() #42

; Function Attrs: sanitize_memtag
declare void @f_sanitize_memtag() #43

; Function Attrs: sanitize_realtime
declare void @f_sanitize_realtime() #44

; Function Attrs: sanitize_realtime_blocking
declare void @f_sanitize_realtime_blocking() #45

; Function Attrs: sanitize_alloc_token
declare void @f_sanitize_alloc_token() #46

; Function Attrs: speculative_load_hardening
declare void @f_speculative_load_hardening() #47

; Function Attrs: speculatable
declare void @f_speculatable() #48

; Function Attrs: ssp
declare void @f_ssp() #49

; Function Attrs: sspstrong
declare void @f_sspstrong() #50

; Function Attrs: sspreq
declare void @f_sspreq() #51

; Function Attrs: strictfp
declare void @f_strictfp() #52

; Function Attrs: uwtable(sync)
declare void @f_uwtable_sync() #53

; Function Attrs: uwtable
declare void @f_uwtable_async() #54

; Function Attrs: nocf_check
declare void @f_nocf_check() #55

; Function Attrs: shadowcallstack
declare void @f_shadowcallstack() #56

; Function Attrs: mustprogress
declare void @f_mustprogress() #57

; Function Attrs: vscale_range(1,16)
declare void @f_vscale_range() #58

; Function Attrs: vscale_range(2,0)
declare void @f_vscale_range_unbounded() #59

; Function Attrs: nocreateundeforpoison
declare void @f_nocreateundeforpoison() #60

; Function Attrs:
declare void @f_string_key_value() #61

; Function Attrs:
declare void @f_string_key_only() #62

; Function Attrs:
declare void @f_string_escaped() #63

; Function Attrs: noinline optnone
declare void @f_optnone() #64

; Function Attrs: allocsize(0)
declare ptr @f_allocsize_one(i64 %0) #65

; Function Attrs: allocsize(0,1)
declare ptr @f_allocsize_two(i64 %0, i64 %1) #66

; Function Attrs: jumptable
declare void @f_jumptable() unnamed_addr #67

; Function Attrs: nounwind uwtable willreturn memory(argmem: read)
declare void @f_many() #68

; Function Attrs: nounwind uwtable willreturn memory(argmem: read)
declare void @f_many_again() #68

attributes #0 = { alignstack=16 }
attributes #1 = { alwaysinline }
attributes #2 = { cold }
attributes #3 = { convergent }
attributes #4 = { disable_sanitizer_instrumentation }
attributes #5 = { fn_ret_thunk_extern }
attributes #6 = { hot }
attributes #7 = { inlinehint }
attributes #8 = { memory(none) }
attributes #9 = { memory(argmem: readwrite) }
attributes #10 = { memory(inaccessiblemem: write) }
attributes #11 = { memory(argmem: read, inaccessiblemem: readwrite) }
attributes #12 = { minsize }
attributes #13 = { naked }
attributes #14 = { nobuiltin }
attributes #15 = { nocallback }
attributes #16 = { nodivergencesource }
attributes #17 = { noduplicate }
attributes #18 = { nofree }
attributes #19 = { noimplicitfloat }
attributes #20 = { noinline }
attributes #21 = { nomerge }
attributes #22 = { nonlazybind }
attributes #23 = { noprofile }
attributes #24 = { skipprofile }
attributes #25 = { noredzone }
attributes #26 = { noreturn }
attributes #27 = { norecurse }
attributes #28 = { willreturn }
attributes #29 = { nosync }
attributes #30 = { nounwind }
attributes #31 = { nosanitize_bounds }
attributes #32 = { nosanitize_coverage }
attributes #33 = { null_pointer_is_valid }
attributes #34 = { optdebug }
attributes #35 = { optforfuzzing }
attributes #36 = { optsize }
attributes #37 = { returns_twice }
attributes #38 = { safestack }
attributes #39 = { sanitize_address }
attributes #40 = { sanitize_memory }
attributes #41 = { sanitize_thread }
attributes #42 = { sanitize_hwaddress }
attributes #43 = { sanitize_memtag }
attributes #44 = { sanitize_realtime }
attributes #45 = { sanitize_realtime_blocking }
attributes #46 = { sanitize_alloc_token }
attributes #47 = { speculative_load_hardening }
attributes #48 = { speculatable }
attributes #49 = { ssp }
attributes #50 = { sspstrong }
attributes #51 = { sspreq }
attributes #52 = { strictfp }
attributes #53 = { uwtable(sync) }
attributes #54 = { uwtable }
attributes #55 = { nocf_check }
attributes #56 = { shadowcallstack }
attributes #57 = { mustprogress }
attributes #58 = { vscale_range(1,16) }
attributes #59 = { vscale_range(2,0) }
attributes #60 = { nocreateundeforpoison }
attributes #61 = { "target-cpu"="x86-64" }
attributes #62 = { "no-trapping-math" }
attributes #63 = { "odd \22key\22"="odd\\value" }
attributes #64 = { noinline optnone }
attributes #65 = { allocsize(0) }
attributes #66 = { allocsize(0,1) }
attributes #67 = { jumptable }
attributes #68 = { nounwind uwtable willreturn memory(argmem: read) "frame-pointer"="all" }
