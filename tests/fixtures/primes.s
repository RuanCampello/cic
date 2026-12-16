  #
  # modelo de saida para o compilador
  #

  .section .bss
  .lcomm var_found, 8
  .lcomm var_n, 8

  .section .text
  .globl _start

_start:
  mov $0, %rax
  mov %rax, var_n
  mov $0, %rax
  mov %rax, var_found
  mov $0, %rax
  mov %rax, var_n
Linicio0:
  mov $30, %rax
  push %rax
  mov var_n, %rax
  pop %rbx
  xor %rcx, %rcx
  cmp %rbx, %rax
  setl %cl
  mov %rcx, %rax
  cmp $0, %rax
  jz Lfim0
  mov var_n, %rax
  push %rax
  call fun_prime
  add $8, %rsp
  cmp $0, %rax
  jz Lfalso1
  mov var_n, %rax
  call imprime_num
  mov $1, %rax
  push %rax
  mov var_found, %rax
  pop %rbx
  add %rbx, %rax
  mov %rax, var_found
  jmp Lfim1
Lfalso1:
Lfim1:
  mov $1, %rax
  push %rax
  mov var_n, %rax
  pop %rbx
  add %rbx, %rax
  mov %rax, var_n
  jmp Linicio0
Lfim0:
  mov var_found, %rax

  call imprime_num
  call sair

fun_prime:
  push %rbp
  sub $8, %rsp
  mov %rsp, %rbp
  mov $2, %rax
  mov %rax, 0(%rbp)
Linicio2:
  mov $0, %rax
  push %rax
  mov 24(%rbp), %rax
  push %rax
  mov 0(%rbp), %rax
  push %rax
  mov 0(%rbp), %rax
  pop %rbx
  imul %rbx, %rax
  pop %rbx
  xor %rcx, %rcx
  cmp %rbx, %rax
  setg %cl
  mov %rcx, %rax
  pop %rbx
  xor %rcx, %rcx
  cmp %rbx, %rax
  setz %cl
  mov %rcx, %rax
  cmp $0, %rax
  jz Lcurto3
  mov $0, %rax
  push %rax
  mov 0(%rbp), %rax
  push %rax
  mov 24(%rbp), %rax
  pop %rbx
  cqo
  idiv %rbx
  mov %rdx, %rax
  pop %rbx
  xor %rcx, %rcx
  cmp %rbx, %rax
  setnz %cl
  mov %rcx, %rax
Lcurto3:
  mov $0, %rbx
  xor %rcx, %rcx
  cmp %rbx, %rax
  setnz %cl
  mov %rcx, %rax
  cmp $0, %rax
  jz Lfim2
  mov $1, %rax
  push %rax
  mov 0(%rbp), %rax
  pop %rbx
  add %rbx, %rax
  mov %rax, 0(%rbp)
  jmp Linicio2
Lfim2:
  mov $1, %rax
  push %rax
  mov 24(%rbp), %rax
  pop %rbx
  xor %rcx, %rcx
  cmp %rbx, %rax
  setg %cl
  mov %rcx, %rax
  cmp $0, %rax
  jz Lcurto4
  mov 24(%rbp), %rax
  push %rax
  mov 0(%rbp), %rax
  push %rax
  mov 0(%rbp), %rax
  pop %rbx
  imul %rbx, %rax
  pop %rbx
  xor %rcx, %rcx
  cmp %rbx, %rax
  setg %cl
  mov %rcx, %rax
Lcurto4:
  mov $0, %rbx
  xor %rcx, %rcx
  cmp %rbx, %rax
  setnz %cl
  mov %rcx, %rax
  add $8, %rsp
  pop %rbp
  ret

  .include "runtime.s"
