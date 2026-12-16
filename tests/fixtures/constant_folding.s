  #
  # modelo de saida para o compilador
  #

  .section .bss

  .section .text
  .globl _start

_start:
  mov $4, %rax
  push %rax
  mov $3, %rax
  pop %rbx
  imul %rbx, %rax
  push %rax
  mov $2, %rax
  pop %rbx
  add %rbx, %rax

  call imprime_num
  call sair


  .include "runtime.s"
