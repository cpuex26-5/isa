# isa

cpuex26-5 の ISA, ABI を管理するリポジトリ。
自動で生成されるアセンブラが含まれる。

## ISA

[`isa.toml`](isa.toml) が所謂 Single Source of Truth になっている。
<https://cpuex26-5.github.io/isa/> はこの TOML から自動生成されており、通常はこの URL を参照することで ISA を確認することが想定されている。

ローカルの開発時には `isa.toml` を編集し、`cargo run -- doc` を実行することで生成される `site/index.html` を参照すればよい。

### Releasing

1. `git tag vX.Y.Z`
2. `git push --atomic origin main vX.Y.Z`
3. `gh release create vX.Y.Z`

release した時点で discord の webhook を叩いてメッセージが送信されるので注意。

## アセンブラ

### 使い方

repo 内で次のコマンドを実行することで `prog.s` をアセンブルすることができる：
```
cargo run asm prog.s
```
あるいは、次のコマンドを実行することで、`isa` という名前が `PATH` に入るのでそれを使ってもよい：
```
cargo install --locked --git https://github.com/cpuex26-5/isa --tag vX.Y.Z
```

`prog.s` をアセンブルすると、次のファイルが `prog.s` と同じディレクトリに生成される：

- `prog.bin`: 命令列のバイナリ (little endian)。
- `prog.hex`: 命令列の hex。`$readmemh` で使うことが想定されている。
- `prog.lst`: 各命令のワードアドレスとの対応。人間によるデバッグに使うことが想定される。
- `prog.sym`: ラベルとそのワードアドレスの対応。1 行に `label = 0x7` の形で書かれていて、simulator などが機械的に読むことが想定される。

### アセンブリの仕様

- コメントは `;` で開始する。
- ラベルは `[A-Za-z_][A-Za-z0-9_]*` に match する必要がある。_`.` は使えないので注意！_
- `.globl` `.text` というようなアセンブラの疑似命令は CPU 実験には必要ないので対応していない。

## Versions

version は git tag で管理されていて、semantic versioning にしたがうものとする：`vMAJOR.MINOR.PATCH`.
version 番号は互換性の破壊の程度にしたがって決められている：

|  | 互換性の程度 |
| --- | --- |
| major | 命令の振舞い・エンコーディングの変更。 |
| minor | （擬似）命令の追加。 |
| patch | ISA を変更しない変更。 |

