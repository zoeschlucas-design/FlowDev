const fs = require("node:fs"),
  esbuild = require("esbuild");
fs.mkdirSync("dist", { recursive: true });
const vocab = fs.readFileSync("../../vocabulary/fsv.tsv", "utf8");
fs.writeFileSync("dist/fsv.tsv", vocab);
const words = vocab
  .trim()
  .split("\n")
  .slice(1)
  .flatMap((row) => row.split("\t").slice(1, 3).join("|").split("|"))
  .filter(Boolean)
  .sort((a, b) => b.length - a.length);
const pattern = (list) =>
  "(?i)\\b(?:" + list.join("|").replaceAll(" ", "[ \\t]+") + ")\\b";
const grammar = {
  name: "Flow",
  scopeName: "source.flow",
  patterns: [
    { name: "comment.line.number-sign.flow", match: "#.*$" },
    {
      name: "string.quoted.double.flow",
      begin: '"',
      end: '"|$',
      patterns: [
        { name: "constant.character.escape.flow", match: '\\\\["\\\\nrt]' },
      ],
    },
    {
      name: "constant.numeric.flow",
      match: "(?<![a-zA-Z0-9])-?[0-9]+(?:\\.[0-9]+)?\\b",
    },
    {
      name: "constant.numeric.written.flow",
      match: pattern(
        "negative zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty thirty forty fifty sixty seventy eighty ninety hundred".split(
          " ",
        ),
      ),
    },
    {
      name: "constant.language.flow",
      match: pattern(["true", "false", "nothing"]),
    },
    {
      name: "storage.type.flow",
      match: pattern(["whole number", "decimal", "boolean", "text"]),
    },
    {
      name: "keyword.control.flow",
      match: pattern([
        ...words,
        "to",
        "from",
        "be",
        "by",
        "as",
        "with",
        "returning",
        "save the answer",
        "equal to",
      ]),
    },
  ],
};
fs.writeFileSync(
  "flow.tmLanguage.json",
  JSON.stringify(grammar, null, 2) + "\n",
);
for (const entry of ["extension", "server"])
  esbuild.buildSync({
    entryPoints: ["src/" + entry + ".js"],
    outdir: "dist",
    platform: "node",
    target: "node18",
    bundle: true,
    external: ["vscode"],
    legalComments: "linked",
  });
const bin = "../../target/release/flow";
if (
  process.platform === "linux" &&
  process.arch === "x64" &&
  fs.existsSync(bin)
)
  fs.copyFileSync(bin, "dist/flow-linux-x64");
// Include redistribution notices only for packages used by the runtime bundles.
const bundled = new Set();
for (const file of ["extension.js", "server.js"]) {
  const source = fs.readFileSync("dist/" + file, "utf8");
  for (const m of source.matchAll(/node_modules\/([a-z0-9-]+)\//g))
    bundled.add(m[1]);
}
let notices = "";
for (const pkg of [...bundled].sort()) {
  const dir = "node_modules/" + pkg;
  const license = fs
    .readdirSync(dir)
    .find((file) => /^license(\.|$)/i.test(file));
  if (!license) throw Error("Missing license for " + pkg);
  notices +=
    "\n## " +
    pkg +
    "\n\n" +
    fs.readFileSync(dir + "/" + license, "utf8") +
    "\n";
}
fs.writeFileSync("dist/ThirdPartyNotices.txt", notices);
