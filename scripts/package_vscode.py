#!/usr/bin/env python3
"""Package editors/vscode into a zero-dependency .vsix archive."""

from __future__ import annotations

import argparse
import html
import json
import pathlib
import sys
import zipfile

CONTENT_TYPES_XML = """<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".json" ContentType="application/json" />
  <Default Extension=".js" ContentType="application/javascript" />
  <Default Extension=".md" ContentType="text/markdown" />
  <Default Extension=".jpg" ContentType="image/jpeg" />
  <Default Extension=".png" ContentType="image/png" />
  <Default Extension=".txt" ContentType="text/plain" />
  <Default Extension=".vsixmanifest" ContentType="text/xml" />
</Types>
"""


def build_manifest(pkg: dict[str, object], ext_dir: pathlib.Path, publisher: str) -> str:
    name = html.escape(str(pkg.get("name", "jolt")))
    version = html.escape(str(pkg.get("version", "0.0.0")))
    display_name = html.escape(str(pkg.get("displayName", name)))
    description = html.escape(str(pkg.get("description", "")))
    pub = html.escape(publisher)
    engines = pkg.get("engines")
    vscode_engine = "^1.75.0"
    if isinstance(engines, dict) and isinstance(engines.get("vscode"), str):
        vscode_engine = html.escape(engines["vscode"])
    categories = pkg.get("categories")
    cats = ",".join(str(c) for c in categories) if isinstance(categories, list) else "Programming Languages"
    cats_xml = html.escape(cats)

    extra_meta: list[str] = []
    assets: list[str] = [
        '    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" />',
        '    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true" />',
    ]
    icon = pkg.get("icon")
    if isinstance(icon, str) and (ext_dir / icon).is_file():
        icon_xml = html.escape(icon)
        extra_meta.append(f"    <Icon>extension/{icon_xml}</Icon>")
        assets.append(
            f'    <Asset Type="Microsoft.VisualStudio.Services.Icons.Default" Path="extension/{icon_xml}" Addressable="true" />'
        )
    if (ext_dir / "LICENSE").is_file():
        extra_meta.append("    <License>extension/LICENSE</License>")
        assets.append(
            '    <Asset Type="Microsoft.VisualStudio.Services.Content.License" Path="extension/LICENSE" Addressable="true" />'
        )
    meta_block = ("\n" + "\n".join(extra_meta)) if extra_meta else ""
    assets_block = "\n".join(assets)

    return f"""<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="{name}" Version="{version}" Publisher="{pub}" />
    <DisplayName>{display_name}</DisplayName>
    <Description xml:space="preserve">{description}</Description>
    <Categories>{cats_xml}</Categories>{meta_block}
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="{vscode_engine}" />
    </Properties>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code" />
  </Installation>
  <Dependencies />
  <Assets>
{assets_block}
  </Assets>
</PackageManifest>
"""


def package_vsix(ext_dir: pathlib.Path, output: pathlib.Path | None, publisher: str | None) -> pathlib.Path:
    pkg_path = ext_dir / "package.json"
    if not pkg_path.is_file():
        raise FileNotFoundError(f"missing {pkg_path}")
    pkg = json.loads(pkg_path.read_text(encoding="utf-8"))
    name = str(pkg.get("name", "jolt"))
    version = str(pkg.get("version", "0.0.0"))
    resolved_publisher = publisher if publisher else str(pkg.get("publisher", "wckd"))
    out_path = output if output is not None else ext_dir.parent.parent / "build" / f"{name}-{version}.vsix"
    out_path.parent.mkdir(parents=True, exist_ok=True)

    manifest_xml = build_manifest(pkg, ext_dir, resolved_publisher)
    files = sorted(
        p for p in ext_dir.rglob("*")
        if p.is_file() and not p.name.endswith(".vsix") and ".git" not in p.parts
    )

    with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("[Content_Types].xml", CONTENT_TYPES_XML.encode("utf-8"))
        zf.writestr("extension.vsixmanifest", manifest_xml.encode("utf-8"))
        for file_path in files:
            rel = file_path.relative_to(ext_dir).as_posix()
            zf.write(file_path, f"extension/{rel}")
    return out_path


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="Build a VS Code .vsix package for Jolt.")
    parser.add_argument("--source", default="editors/vscode", help="Extension directory")
    parser.add_argument("-o", "--output", default=None, help="Output .vsix file path")
    parser.add_argument("--publisher", default=None, help="Override VSIX publisher ID (defaults to package.json)")
    args = parser.parse_args(argv)

    ext_dir = pathlib.Path(args.source).resolve()
    out_arg = pathlib.Path(args.output).resolve() if args.output else None
    out_path = package_vsix(ext_dir, out_arg, args.publisher)
    print(out_path)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
