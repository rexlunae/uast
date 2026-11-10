/* Two AMDGPU kernels for the code-object and assembly fixtures. */
__attribute__((amdgpu_kernel)) void scale(float *out, const float *in, float k, int n) {
  int i = __builtin_amdgcn_workitem_id_x() + __builtin_amdgcn_workgroup_id_x() * 64;
  if (i < n)
    out[i] = in[i] * k + 2.5f;
}

__attribute__((amdgpu_kernel)) void sum(int *out, const int *in, int n) {
  int total = 0;
  for (int i = 0; i < n; i++)
    total += in[i] ^ 0x12345;
  *out = total;
}
