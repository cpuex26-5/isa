#!/bin/sh
# Regenerates all.hex from all.s with GNU as. Needs riscv64-unknown-elf-{as,ld,objcopy}.
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# customasm → GNU: comments, `.s` on float names, and the rounding mode fixed to rne.
perl -pe '
  s/;/#/;
  s/^(\s*)(fadd|fsub|fmul|fdiv|fsqrt|fcvt\.w\.s|fcvt\.s\.w)(\s.*)$/$1$2$3, rne/;
  s/^(\s*)(fadd|fsub|fmul|fdiv|fsqrt|fsgnjn|fsgnjx|fsgnj|fmin|fmax|feq|flt|fle)(?=\s)/$1$2.s/;
' all.s > "$tmp/gnu.s"
riscv64-unknown-elf-as -march=rv32if -mabi=ilp32f -mno-relax -o "$tmp/all.o" "$tmp/gnu.s"
riscv64-unknown-elf-ld -m elf32lriscv -Ttext=0 -e 0 -o "$tmp/all.elf" "$tmp/all.o"
riscv64-unknown-elf-objcopy -O binary "$tmp/all.elf" "$tmp/all.bin"
od -An -v -tx4 "$tmp/all.bin" | tr -s ' ' '\n' | sed '/^$/d' > all.hex
