# isa

See [`isa.toml`](isa.toml), the single source of truth of the ISA.
The doc generated from it is at <https://cpuex26-5.github.io/isa/>.

To generate the doc locally, run `cargo run -- doc`; it writes `site/index.html`.

## Assembler

Install `isa` of a version, and assemble a program with it:

```
cargo install --locked --git https://github.com/cpuex26-5/isa --tag vX.Y.Z
isa asm prog.s
```

`isa asm` writes the following next to `prog.s`:

- `prog.bin`: the instruction words, little-endian.
- `prog.hex`: one instruction word per line, for `$readmemh`.
- `prog.lst`: the addresses and bytes with the source lines.

The input follows [customasm](https://github.com/hlorenzi/customasm): comments start with `;`, and labels match `[A-Za-z_][A-Za-z0-9_]*`.
The instructions are placed from address 0.
Beyond 64 KiB, `isa asm` warns and still writes the output.

## Versions

A version is a git tag `vMAJOR.MINOR.PATCH` with a GitHub Release.
The kind of a release is decided by whether existing assembly and machine code still work.

| Kind | Changes since the previous tag |
| --- | --- |
| major | removing or renaming an instruction; changing an encoding, a behavior, an immediate width, a register alias, an ABI rule, an MMIO address or the memory layout |
| minor | adding an instruction, an MMIO register or a pseudo-instruction |
| patch | fixes that leave the ISA as it is |

A release takes the largest kind among its changes.
The version number does not say whether the simulator or the core has work to do; the top of the release notes does.

## Comparing versions

Open the following URL to see how `isa.toml` changed from `<old>` to `<new>`.

```
https://github.com/cpuex26-5/isa/compare/<old>...<new>#diff-427ed8a84b5b67c0b7fd1613e902d3509ed59aa7db410b430a8eef8639760ac0
```

`<old>` and `<new>` need not be adjacent: replace `<old>` to compare distant versions.

## Releasing

1. Push the tag `vX.Y.Z`.
2. Publish the GitHub Release of `vX.Y.Z` with the notes below.

Publishing appends a link to the comparison with the previous version to the notes (except for the first release), and posts them to Discord through the repository secret `DISCORD_WEBHOOK_URL`.

### Release notes

```
## 各班の対応
- simulator: 要 — fmin, fmax を実装
- core: 要 — 同上
- compiler: 任意 — fmin, fmax が使える
- アセンブラ: `isa` をこの版で入れ直す

## 変更
- 命令 fmin, fmax を追加
- 擬似命令 fabs を追加
```
