# Jolt for VS Code

Syntax highlighting for `.jolt` files. It is not published yet. To use it,
link this folder into the VS Code extensions folder and restart VS Code:

```bash
ln -s "$(pwd)/editors/vscode" ~/.vscode/extensions/jolt
```

The grammar is a TextMate grammar,
[`syntaxes/jolt.tmLanguage.json`](syntaxes/jolt.tmLanguage.json), so any
editor that reads TextMate grammars can use the same file.

It colours by pattern and does not know what a name refers to. In
`Map<string, User>` the `<` and `>` are coloured as operators.
