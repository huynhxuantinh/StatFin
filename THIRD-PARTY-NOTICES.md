# StatFin distribution notes

The [MIT license](LICENSE) covers the original StatFin source code. Third-party code, artwork and fonts retain their own terms. Permission to distribute the StatFin logo, wallpapers and corresponding thumbnails with the app does not grant a separate license to reuse those assets.

Be Vietnam Pro, Manrope and Nunito are bundled under their respective SIL Open Font Licenses. The license texts are in [packaging/fonts](packaging/fonts) and in the installed licenses directory.

Rust dependencies are listed in [Cargo.lock](Cargo.lock). The Windows helper uses the packages in [the Windows x64 lock file](packaging/win-x64.lock.json). The helper ships with a self-contained .NET runtime and its notices. LibreHardwareMonitorLib, BlackSharp.Core, DiskInfoToolkit and RAMSPDToolkit-NDD use MPL-2.0. HidSharp uses Apache-2.0. Package versions and source links are available from the corresponding NuGet package pages.

- [LibreHardwareMonitorLib 0.9.6](https://www.nuget.org/packages/LibreHardwareMonitorLib/0.9.6)
- [BlackSharp.Core 1.0.7](https://www.nuget.org/packages/BlackSharp.Core/1.0.7)
- [DiskInfoToolkit 1.1.2](https://www.nuget.org/packages/DiskInfoToolkit/1.1.2)
- [RAMSPDToolkit-NDD 1.4.2](https://www.nuget.org/packages/RAMSPDToolkit-NDD/1.4.2)
- [HidSharp 2.6.4](https://www.nuget.org/packages/HidSharp/2.6.4)

StatFin uses NVML from an installed NVIDIA driver when available. The installer does not redistribute NVIDIA drivers or PawnIO.
