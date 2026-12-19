//! The cpuex26-5 ISA, loaded from `isa.toml`.

use std::collections::HashSet;

use indexmap::IndexMap;
use serde::{Deserialize, Deserializer};

use crate::format::Format;
use crate::insn::{Instruction, Pseudo, RawInstruction, RawPseudo};

/// The ISA described by `isa.toml`.
pub(crate) struct Isa {
    pub(crate) notation: Vec<Notation>,
    pub(crate) formats: Vec<Format>,
    pub(crate) registers: Registers,
    pub(crate) mmio: Vec<Mmio>,
    pub(crate) instructions: Vec<Instruction>,
    pub(crate) pseudo: Vec<Pseudo>,
    pub(crate) notes: Vec<Note>,
}

impl Isa {
    /// Parses the text of an `isa.toml`.
    pub(crate) fn parse(src: &str) -> Result<Isa, Error> {
        let src: Source = toml::from_str(src)?;
        let formats = src
            .formats
            .iter()
            .map(|(name, layout)| Format::parse(name, layout, &src.fields))
            .collect::<Result<Vec<_>, _>>()?;
        let instructions = src
            .instructions
            .into_iter()
            .map(|raw| Instruction::new(raw, &formats))
            .collect::<Result<Vec<_>, _>>()?;
        for (i, a) in instructions.iter().enumerate() {
            // `a` and `b` collide when no bit fixed by both tells them apart.
            if let Some(b) = instructions[i + 1..]
                .iter()
                .find(|b| a.mask & b.mask & (a.pattern ^ b.pattern) == 0)
            {
                return Err(Error::Invalid {
                    at: format!("instruction {}", b.name),
                    msg: format!("its encoding collides with `{}`", a.name),
                });
            }
        }
        let pseudo = src
            .pseudo
            .into_iter()
            .map(|raw| Pseudo::new(raw, &instructions, &src.registers))
            .collect::<Result<Vec<_>, _>>()?;
        // A pseudo-instruction may share the name of an instruction, which it overrides.
        let (mut insns, mut pseudos) = (HashSet::new(), HashSet::new());
        if let Some(dup) = instructions
            .iter()
            .map(|i| &i.name)
            .find(|&n| !insns.insert(n))
            .or_else(|| pseudo.iter().map(|p| &p.name).find(|&n| !pseudos.insert(n)))
        {
            return Err(Error::Invalid {
                at: "isa.toml".to_owned(),
                msg: format!("duplicate name `{dup}`"),
            });
        }
        Ok(Isa {
            notation: src.notation,
            formats,
            registers: src.registers,
            mmio: src.mmio,
            instructions,
            pseudo,
            notes: src.notes,
        })
    }

    /// The `isa.toml` of this repository, embedded at build time.
    pub(crate) fn embedded() -> Result<Isa, Error> {
        Isa::parse(include_str!("../isa.toml"))
    }

    /// Whether a pseudo-instruction overrides the instruction `name`.
    pub(crate) fn overrides(&self, name: &str) -> bool {
        self.pseudo.iter().any(|ps| ps.name == name)
    }

    pub(crate) fn instruction(&self, name: &str) -> Option<&Instruction> {
        self.instructions.iter().find(|insn| insn.name == name)
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error(transparent)]
    Toml(#[from] toml::de::Error),
    #[error("{at}: {msg}")]
    Invalid { at: String, msg: String },
}

/// `isa.toml` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    notation: Vec<Notation>,
    fields: IndexMap<String, u32>,
    formats: IndexMap<String, String>,
    registers: Registers,
    mmio: Vec<Mmio>,
    instructions: Vec<RawInstruction>,
    pseudo: Vec<RawPseudo>,
    notes: Vec<Note>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Notation {
    pub(crate) sym: String,
    pub(crate) desc: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registers {
    pub(crate) x: Vec<Register>,
    pub(crate) f: Vec<Register>,
}

/// A register file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Bank {
    X,
    F,
}

impl Bank {
    /// `an x register` or `an f register`, for messages.
    pub(crate) fn noun(self) -> &'static str {
        match self {
            Bank::X => "an x register",
            Bank::F => "an f register",
        }
    }
}

impl Registers {
    /// The names of the registers in `bank` with their numbers: `x0`…`x31` (`f0`…), then the ABI names.
    pub(crate) fn names(&self, bank: Bank) -> Vec<(String, u32)> {
        let (prefix, regs) = match bank {
            Bank::X => ("x", &self.x),
            Bank::F => ("f", &self.f),
        };
        let numbered = (0..).zip(regs).map(|(i, _)| (format!("{prefix}{i}"), i));
        let abi = (0..)
            .zip(regs)
            .flat_map(|(i, reg)| reg.abi.iter().map(move |name| (name.clone(), i)));
        numbered.chain(abi).collect()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Register {
    #[serde(deserialize_with = "one_or_many")]
    pub(crate) abi: Vec<String>,
    pub(crate) role: String,
    pub(crate) saver: Option<Saver>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Saver {
    Caller,
    Callee,
}

impl Saver {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Saver::Caller => "caller",
            Saver::Callee => "callee",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Mmio {
    pub(crate) addr: u32,
    pub(crate) name: String,
    pub(crate) dir: Access,
    pub(crate) desc: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Access {
    R,
    W,
    Rw,
}

impl Access {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Access::R => "r",
            Access::W => "w",
            Access::Rw => "rw",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Note {
    pub(crate) title: String,
    pub(crate) body: String,
}

fn one_or_many<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(d)? {
        OneOrMany::One(s) => vec![s],
        OneOrMany::Many(v) => v,
    })
}
