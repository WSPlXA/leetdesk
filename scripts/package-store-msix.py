"""Stage the x64 Microsoft Store package. MakeAppx runs separately on Windows."""
import argparse
import re
import shutil
from pathlib import Path
from xml.sax.saxutils import escape, quoteattr

ROOT = Path(__file__).resolve().parents[1]


def manifest(name, publisher, display_publisher, version):
    if not re.fullmatch(r"[A-Za-z0-9.-]{3,50}", name):
        raise ValueError("Invalid package identity Name")
    if not publisher.startswith("CN=") or not publisher[3:].strip():
        raise ValueError("Supply the exact Partner Center Publisher (CN=...)")
    if not display_publisher.strip():
        raise ValueError("Missing Partner Center PublisherDisplayName")
    parts = version.split(".")
    if (len(parts) != 4 or any(not re.fullmatch(r"0|[1-9][0-9]{0,4}", p) for p in parts)
            or not 1 <= int(parts[0]) <= 65535 or any(int(p) > 65535 for p in parts) or parts[3] != '0'):
        raise ValueError("Expected Store package version major.minor.build.0 with positive major")

    return rf'''<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
         IgnorableNamespaces="uap rescap">
  <Identity Name={quoteattr(name)} Publisher={quoteattr(publisher)}
            Version="{version}" ProcessorArchitecture="x64"/>
  <Properties>
    <DisplayName>LeetDesk</DisplayName>
    <PublisherDisplayName>{escape(display_publisher)}</PublisherDisplayName>
    <Logo>Assets\Logo50.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0"/>
  </Dependencies>
  <Resources><Resource Language="zh-CN"/><Resource Language="en-US"/></Resources>
  <Applications>
    <Application Id="LeetDesk" Executable="leetdesk.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="LeetDesk" Description="Offline coding lessons and local notes"
          BackgroundColor="transparent" Square150x150Logo="Assets\Logo150.png" Square44x44Logo="Assets\Logo44.png"/>
    </Application>
  </Applications>
  <Capabilities><rescap:Capability Name="runFullTrust"/></Capabilities>
</Package>
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("identity-name", "publisher", "publisher-display-name", "package-version"):
        parser.add_argument(f"--{arg}", required=True)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--stage", type=Path, required=True)
    args = parser.parse_args()
    xml = manifest(args.identity_name, args.publisher, args.publisher_display_name, args.package_version)
    with args.exe.open("rb") as exe:
        if exe.read(2) != b"MZ":
            parser.error("--exe is not a Windows executable")
    args.stage.mkdir(parents=True, exist_ok=False)
    (args.stage / "AppxManifest.xml").write_text(xml, encoding="utf-8")
    shutil.copy2(args.exe, args.stage / "leetdesk.exe")
    shutil.copy2(ROOT / "LICENSE", args.stage / "LICENSE")
    (args.stage / "Assets").mkdir()
    for n in (44, 50, 150):
        logo = f"Logo{n}.png"
        shutil.copy2(ROOT / "packaging" / "store" / logo, args.stage / "Assets" / logo)


if __name__ == "__main__":
    main()
