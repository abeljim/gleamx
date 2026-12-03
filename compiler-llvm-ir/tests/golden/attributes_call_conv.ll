; ModuleID = 'attributes_call_conv'
source_filename = "attributes_call_conv"
target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"

declare void @cc_ccc()

declare fastcc void @cc_fastcc()

declare coldcc void @cc_coldcc()

declare ghccc void @cc_ghccc()

declare anyregcc void @cc_anyregcc()

declare preserve_mostcc void @cc_preserve_mostcc()

declare preserve_allcc void @cc_preserve_allcc()

declare swiftcc void @cc_swiftcc()

declare cxx_fast_tlscc void @cc_cxx_fast_tlscc()

declare tailcc void @cc_tailcc()

declare cfguard_checkcc void @cc_cfguard_checkcc()

declare swifttailcc void @cc_swifttailcc()

declare preserve_nonecc void @cc_preserve_nonecc()

declare x86_stdcallcc void @cc_x86_stdcallcc()

declare x86_fastcallcc void @cc_x86_fastcallcc()

declare arm_apcscc void @cc_arm_apcscc()

declare arm_aapcscc void @cc_arm_aapcscc()

declare arm_aapcs_vfpcc void @cc_arm_aapcs_vfpcc()

declare msp430_intrcc void @cc_msp430_intrcc()

declare x86_thiscallcc void @cc_x86_thiscallcc()

declare ptx_kernel void @cc_ptx_kernel()

declare ptx_device void @cc_ptx_device()

declare spir_func void @cc_spir_func()

declare spir_kernel void @cc_spir_kernel()

declare intel_ocl_bicc void @cc_intel_ocl_bicc()

declare x86_64_sysvcc void @cc_x86_64_sysvcc()

declare win64cc void @cc_win64cc()

declare x86_vectorcallcc void @cc_x86_vectorcallcc()

declare hhvmcc void @cc_hhvmcc()

declare hhvm_ccc void @cc_hhvm_ccc()

declare avr_intrcc void @cc_avr_intrcc()

declare avr_signalcc void @cc_avr_signalcc()

declare amdgpu_vs void @cc_amdgpu_vs()

declare amdgpu_gs void @cc_amdgpu_gs()

declare amdgpu_ps void @cc_amdgpu_ps()

declare amdgpu_cs void @cc_amdgpu_cs()

declare amdgpu_kernel void @cc_amdgpu_kernel()

declare x86_regcallcc void @cc_x86_regcallcc()

declare amdgpu_hs void @cc_amdgpu_hs()

declare amdgpu_ls void @cc_amdgpu_ls()

declare amdgpu_es void @cc_amdgpu_es()

declare aarch64_vector_pcs void @cc_aarch64_vector_pcs()

declare aarch64_sve_vector_pcs void @cc_aarch64_sve_vector_pcs()

declare amdgpu_gfx void @cc_amdgpu_gfx()

declare aarch64_sme_preservemost_from_x0 void @cc_aarch64_sme_preservemost_from_x0()

declare aarch64_sme_preservemost_from_x2 void @cc_aarch64_sme_preservemost_from_x2()

declare m68k_rtdcc void @cc_m68k_rtdcc()

declare x86_intrcc void @cc_x86_intrcc(ptr byval(i64) %0)

declare cc1000 void @cc_numbered()
