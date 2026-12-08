//! `isa asm`: assembling with customasm and the ruledef of the ISA.

use std::fs;
use std::path::Path;

use anyhow::Context;
use customasm::{asm, diagn, util};

use crate::isa::Isa;
use crate::ruledef::ruledef;

/// The instruction memory: 64 KiB from address 0.
const IMEM_BYTES: usize = 64 * 1024;

/// The name of the ruledef in customasm's messages.
const RULEDEF: &str = "<isa>";

#[derive(Default)]
pub(crate) struct Output {
    pub(crate) bytes: Vec<u8>,
    /// customasm's annotated listing.
    pub(crate) listing: String,
    /// customasm's symbol table: `name = 0x…` per line.
    pub(crate) symbols: String,
}

/// Assembles `src`, called `name` in messages, with the ruledef of `isa`.
/// On failure, returns customasm's report as text.
pub(crate) fn assemble(isa: &Isa, name: &str, src: &str) -> Result<Output, String> {
    let mut report = diagn::Report::new();
    let mut files = util::FileServerMock::new();
    files.add(RULEDEF, ruledef(isa));
    files.add(name, src);
    let result = asm::assemble(
        &mut report,
        &asm::AssemblyOptions::new(),
        &mut files,
        &[RULEDEF, name],
    );
    if report.has_errors() {
        let mut text = Vec::new();
        report.print_all(&mut text, &files, false);
        return Err(String::from_utf8_lossy(&text).into_owned());
    }
    let (Some(decls), Some(defs), Some(output)) = (result.decls, result.defs, result.output) else {
        return Ok(Output::default());
    };
    Ok(Output {
        bytes: output.format_binary(&mut report),
        listing: output.format_annotated(
            &files,
            &util::FormatAnnotatedOptions {
                base: 16,
                addr_base: 16,
                digits_per_group: 2,
                display_labels: true,
            },
        ),
        symbols: decls.symbols.format_default(&decls, &defs),
    })
}

/// One instruction word per line as `%08x`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    let (words, _) = bytes.as_chunks::<4>();
    words
        .iter()
        .map(|&w| format!("{:08x}\n", u32::from_le_bytes(w)))
        .collect()
}

/// Assembles `input`, writing `.bin`, `.hex`, `.lst` and `.sym` next to it.
pub(crate) fn run(isa: &Isa, input: &Path) -> anyhow::Result<()> {
    let src =
        fs::read_to_string(input).with_context(|| format!("cannot read {}", input.display()))?;
    let out = match assemble(isa, &input.display().to_string(), &src) {
        Ok(out) => out,
        Err(report) => {
            eprint!("{report}");
            anyhow::bail!("assembly failed");
        }
    };
    if out.bytes.len() > IMEM_BYTES {
        eprintln!(
            "warning: {} bytes exceed the {IMEM_BYTES}-byte instruction memory",
            out.bytes.len()
        );
    }
    let write = |ext: &str, contents: &[u8]| {
        let path = input.with_extension(ext);
        fs::write(&path, contents).with_context(|| format!("cannot write {}", path.display()))
    };
    write("bin", &out.bytes)?;
    write("hex", hex(&out.bytes).as_bytes())?;
    write("lst", out.listing.as_bytes())?;
    write("sym", out.symbols.as_bytes())
}
