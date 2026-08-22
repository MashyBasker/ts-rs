# tsrs

Rust bindings/tooling around [tree-sitter](https://github.com/tree-sitter/tree-sitter).

## xtask

Vendors the tree-sitter engine source into `vendor/`.

```sh
cargo xtask --engine        # update the vendored tree-sitter engine
cargo xtask --lang c cpp    # update parser/scanner for specific language(s)
```
