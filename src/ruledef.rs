//! The customasm ruledef of the ISA.

use std::fmt::Write as _;

use crate::format::SlotKind;
use crate::insn::{Instruction, Operand, Range};
use crate::isa::{Bank, Isa};

/// The customasm ruledef of `isa`: the subruledefs `xreg` and `freg`, a rule per
/// instruction and per pseudo-instruction candidate, and the bank `text` at address 0.
pub(crate) fn ruledef(isa: &Isa) -> String {
    let mut out = String::new();
    for (bank, name) in [(Bank::X, "xreg"), (Bank::F, "freg")] {
        let names = isa.registers.names(bank);
        let count = names.iter().map(|&(_, num)| num + 1).max().unwrap_or(1);
        let width = count.next_power_of_two().trailing_zeros();
        writeln!(out, "#subruledef {name} {{").unwrap();
        for (reg, num) in names {
            writeln!(out, "    {reg} => {num}`{width}").unwrap();
        }
        out.push_str("}\n");
    }
    out.push_str("#ruledef {\n");
    for insn in &isa.instructions {
        writeln!(out, "    {} => {{", pattern(&insn.name, &insn.operands)).unwrap();
        if let Some(word) = insn.filler("imm") {
            let range = insn
                .range()
                .expect("an instruction with an immediate operand");
            let var = if word == "label" {
                out.push_str("        off = label - $\n");
                "off"
            } else {
                word
            };
            writeln!(out, "        {}", check(var, word, &range)).unwrap();
        }
        writeln!(out, "        $le({})", encoding(insn)).unwrap();
        out.push_str("    }\n");
    }
    out.push_str("}\n#bankdef text { #addr 0, #outp 0 }\n");
    out
}

/// The pattern of a rule, such as `lw {rd: xreg}, {imm}({rs1: xreg})`.
fn pattern(name: &str, operands: &[Operand]) -> String {
    let params: Vec<String> = operands
        .iter()
        .map(|&o| match (o, o.bank()) {
            (Operand::Mem, _) => "{imm}({rs1: xreg})".to_owned(),
            (_, Some(Bank::X)) => format!("{{{o}: xreg}}"),
            (_, Some(Bank::F)) => format!("{{{o}: freg}}"),
            (_, None) => format!("{{{o}}}"),
        })
        .collect();
    match params.is_empty() {
        true => name.to_owned(),
        false => format!("{name} {}", params.join(", ")),
    }
}

/// An `$assert` that `var` is in `range`, naming it `word` in the message.
fn check(var: &str, word: &str, range: &Range) -> String {
    let mut cond = format!("{var} >= {} && {var} < {}", range.start, range.end);
    let msg = match range.align {
        0 => format!("{word} must be in {range}"),
        align => {
            let unit = 1i64 << align;
            write!(cond, " && {var} % {unit} == 0").unwrap();
            format!("{word} must be a multiple of {unit} in {range}")
        }
    };
    format!("$assert({cond}, \"{msg}\")")
}

/// A bit of an instruction word.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bit {
    Fixed(bool),
    /// A bit of the register in the field filled by this operand word.
    Reg(&'static str),
    /// Bit `n` of the immediate.
    Imm(u32),
}

/// The instruction word as an expression, such as `imm[11:0] @ rs1 @ 0b000 @ rd @ 0b0010011`.
fn encoding(insn: &Instruction) -> String {
    let var = match insn.filler("imm") {
        Some("label") => "off",
        Some(word) => word,
        None => "",
    };
    let bits: Vec<Bit> = insn
        .format
        .slots
        .iter()
        .flat_map(|slot| (slot.lo..=slot.hi).rev().map(move |pos| (slot, pos)))
        .map(|(slot, pos)| match &slot.kind {
            _ if insn.mask & (1 << pos) != 0 => Bit::Fixed(insn.pattern & (1 << pos) != 0),
            SlotKind::Field(field) => Bit::Reg(insn.filler(field).expect("checked at load")),
            SlotKind::Imm(imm) => Bit::Imm(imm[(slot.hi - pos) as usize]),
        })
        .collect();
    let mut parts = Vec::new();
    let mut rest = &bits[..];
    while let Some(&first) = rest.first() {
        // The run of bits that `first` starts.
        let run = 1 + rest[1..]
            .iter()
            .zip(1..)
            .take_while(|&(&bit, k)| match (first, bit) {
                (Bit::Fixed(_), Bit::Fixed(_)) => true,
                (Bit::Reg(a), Bit::Reg(b)) => a == b,
                (Bit::Imm(hi), Bit::Imm(n)) => hi.checked_sub(k) == Some(n),
                _ => false,
            })
            .count();
        parts.push(match first {
            Bit::Fixed(_) => {
                let digits: String = rest[..run]
                    .iter()
                    .map(|&bit| if bit == Bit::Fixed(true) { '1' } else { '0' })
                    .collect();
                format!("0b{digits}")
            }
            Bit::Reg(word) => word.to_owned(),
            Bit::Imm(hi) => format!("{var}[{hi}:{}]", hi + 1 - run as u32),
        });
        rest = &rest[run..];
    }
    parts.join(" @ ")
}
