# CIC

Compiler for the Fun language, written in Rust. It generates x86-64 assembly for Linux.

**Group:** Ruan Campello - 20240101758 (solo)

## Building

Needs Rust 1.89 or newer, plus `as` and `ld` (binutils).

```sh
cargo build --release
```

## Running

To generate an executable from `program.ci`:

```sh
target/release/cic build program.ci -O -o program.s
cp asm/runtime.s .
as --64 -o program.o program.s
ld -o program program.o
./program
```

`-O` turns the optimisations on and can be left out. The other commands are:

```sh
target/release/cic run   program.ci   # compiles and runs, also takes -O
target/release/cic eval  program.ci   # interprets
target/release/cic parse program.ci   # prints the syntax tree
target/release/cic lex   program.ci   # prints the tokens
```

## Tests

```sh
cargo test
```

The programs used by the tests are in `tests/fixtures/`.

## Extensions

Added in the final project:

- **Optimisation** (`-O`): `src/optimise.rs` folds constants, removes dead code and runs
  calls to pure functions at compile time.
- **`print(E);`** writes a value to the screen
- **`%`** (remainder) and **`!=`**
- **`&&` and `||`** with short-circuit evaluation

Already in Atividade 10, as syntactic sugar (`src/desugar.rs`): `+=` `-=` `*=` `/=`, `++` `--`,
`<=` `>=`, unary `-` and `!`, `if` without `else`, `var x;` and `for`.

```
var n;

fun prime(x) {
  var d = 2;
  while d * d <= x && x % d != 0 { d++; }
  return x > 1 && d * d > x;
}

main {
  for (n = 0; n < 30; n++) {
    if prime(n) { print(n); }
  }
  return 0;
}
```

## LLM usage

I used an LLM to implement the syntax tree printing (`src/frontend/tree.rs`), to validate the
generated assembly, and for help with the assembly generation of comparisons and commands
(`if`/`while`). An LLM (Claude) wrote the extensions of Atividade 10 and their tests following
my design guidelines, and I reviewed them. It also wrote the extensions of the final project
and their tests. Everything else was written by me.
