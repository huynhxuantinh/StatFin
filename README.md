# StatFin

Performance at a glance

[**Tải StatFin v0.7.1 Beta cho Windows x64**](https://github.com/huynhxuantinh/StatFin/releases/download/v0.7.1/StatFin-Setup-x64.exe) · [Ghi chú phát hành và SHA-256](https://github.com/huynhxuantinh/StatFin/releases/tag/v0.7.1)

> Bộ cài chưa ký số. Smart App Control có thể chặn ứng dụng.

StatFin hiển thị các chỉ số bạn chọn trên bảng nổi và chỉ đo những mục đang bật. Theo dõi CPU, GPU, RAM, VRAM, tốc độ ổ đĩa và mạng. Trên máy có cảm biến tương thích, bạn còn có thể xem công suất, nhiệt độ, tốc độ quạt và mức sạc hoặc xả pin.

![Tổng quan StatFin với lựa chọn GPU và bản xem trước bảng nổi](docs/images/overview.png)

<details>
<summary>Xem cách tùy chỉnh màu sắc, phông chữ và hình nền</summary>

![Tùy chỉnh giao diện StatFin](docs/images/appearance.png)

</details>


[Code signing policy](CODE_SIGNING.md) · [Quyền riêng tư](PRIVACY.md) · [Giấy phép MIT](LICENSE) · [Thành phần bên thứ ba](THIRD-PARTY-NOTICES.md)

## Bản cài đặt cho Windows x64

Bộ cài hiện chưa có chữ ký số. Windows có thể chặn file khi không xác minh được nhà phát hành. Xem [Code signing policy](CODE_SIGNING.md).

Chạy `StatFin-Setup-x64.exe`. Mở **StatFin** từ Desktop hoặc Start. Khi đăng nhập, lối tắt Startup chạy `StatFin.exe --startup`, chỉ hiện bảng nổi và biểu tượng khay. Cửa sổ chính mở khi nhấp vào biểu tượng hoặc mở lại app. Để tắt tự chạy, mở `shell:startup` bằng Win + R rồi bỏ lối tắt StatFin. Gỡ ứng dụng từ mục ứng dụng đã cài của Windows.

Trên máy Windows x64 khác, dùng bộ cài đầy đủ. Khi mở lần đầu bằng tài khoản thuộc nhóm quản trị viên, chọn **Yes** cho `StatFin-Sensors.exe`. Bộ cài này kèm .NET 10 và đặt phần cảm biến trong `Program Files\Hardware Monitor Sensors`. Tác vụ Windows gắn với tài khoản đang xác nhận trên máy đó. Dùng chính tài khoản này để chạy app. Nếu phải nhập thông tin của một tài khoản quản trị khác, app có thể không dùng được tác vụ đó. Máy cần driver PawnIO và cảm biến tương thích để đọc °C và W của CPU.

Mỗi lần mở, app yêu cầu tác vụ **Hardware Monitor - CPU** đọc cảm biến. Nếu thiếu tác vụ hoặc thành phần cảm biến, app sẽ xin quyền thiết lập lại. Nếu tác vụ đã bị vô hiệu hóa, app giữ nguyên trạng thái đó. Để gỡ hoàn toàn, thoát app rồi gỡ cả **StatFin** và **StatFin Sensors** trong phần ứng dụng đã cài của Windows từ tài khoản đã thiết lập.

Để tạo lại bộ cài, dùng PowerShell 7 chạy `.\tools\package.ps1` với Rust, Windows SDK, .NET SDK 10 và Inno Setup 7 (ISCC.exe trong PATH hoặc `target\packaging\inno`). Tệp xuất là `target\packaging\StatFin-Setup-x64.exe`. File `SHA256SUMS` trong cùng thư mục ghi mã kiểm tra của năm tệp do StatFin tạo.

## Giao diện

Mục **Giao diện** có hai thẻ. Mọi lựa chọn được lưu tự động trên máy.

- **Hình nền**: ba nền có sẵn (Cực quang, Hoàng hôn, Sương mù), mười ảnh đóng gói kèm app và nút **Nhập ảnh** để chọn ảnh từ máy (JPG, PNG, WebP, BMP). StatFin căn giữa và cắt phần thừa để ảnh phủ cửa sổ.
- **Tùy chỉnh**: chế độ sáng, tối hoặc theo Windows, màu chủ đề, phông chữ, độ tối (hoặc độ sáng) của nền và độ đậm của thẻ, kèm khung xem trước. **Về mặc định** khôi phục giao diện ban đầu.

App lưu lựa chọn và đường dẫn ảnh trong `statfin-theme.txt` cạnh tệp chạy. Nếu đổi tên hoặc di chuyển ảnh riêng, hãy chọn lại. Nền chỉ áp dụng cho cửa sổ chính. Bảng nổi vẫn trong suốt.

## Cửa sổ chính và bảng nổi

Lần đầu mở, bảng nổi nằm ở góc trên bên phải với kích thước 75%, bật bấm xuyên và chọn GPU tự động. Bảng hiển thị mức sử dụng, nhiệt độ và công suất của CPU và GPU cùng dung lượng RAM đang dùng trên tổng RAM. StatFin bỏ qua các mục không hỗ trợ và ưu tiên lựa chọn đã lưu. Nhấn **Ctrl + Alt + L** để tắt bấm xuyên khi muốn kéo bảng.

Khi chạy từ mã nguồn, mở `target\release\overlay.exe` để xem cửa sổ StatFin trên thanh tác vụ. StatFin chỉ đo các chỉ số đã tích. Bỏ tích để ngừng đo từ lần cập nhật tiếp theo. Khi bật lại, một số chỉ số cần 1–2 giây để lấy mẫu mới. Nhiệt độ và công suất CPU dùng chung một lần cập nhật phần cứng. Windows có thể yêu cầu xác nhận một lần khi nâng cấp thành phần cảm biến. Dấu tích cho biết chỉ số đang bật. Bên phải là bản xem trước, tự thu nhỏ nếu bảng vượt quá khung. Các thanh màu hiển thị mức sử dụng CPU, GPU, RAM và VRAM. Nút **Hiện tất cả** chọn lại mọi chỉ số khả dụng (tối đa 16).

Khi mở, StatFin kiểm tra pin, ổ SSD, GPU và các kênh quạt do máy cung cấp. Các mục không phát hiện được sẽ ẩn. Nếu chỉ đọc được một kênh quạt, mục này mang tên **Quạt**. Tốc độ 0 RPM vẫn được nhận diện. Việc kiểm tra quạt diễn ra một lần khi khởi động, sau đó chỉ các mục được tích mới được đo định kỳ. Nếu tất cả mục đã lưu đều không khả dụng, bảng nổi tạm hiện RAM. Khởi động lại để nhận diện lại sau khi thay phần cứng.

**SSD** hiển thị tốc độ đọc (R) và ghi (W) cộng dồn trên các phân vùng có ký tự ổ đĩa cố định mà Windows báo không có độ trễ tìm kiếm cơ học. **NET** hiển thị lưu lượng tải xuống (↓) và tải lên (↑) qua các bộ điều hợp mạng vật lý đang kết nối, bao gồm lưu lượng nội mạng. Các giá trị cập nhật mỗi giây, tự đổi đơn vị theo hệ thập phân (1 MB/s = 1.000.000 byte/giây). Dấu -- cho biết chưa có dữ liệu.

**Pin · Sạc / xả** hiển thị công suất ròng tại pin. Dấu + là đang sạc, dấu - là đang xả, 0 W là pin nghỉ. Công suất này khác công suất đầu vào của bộ sạc. **Quạt CPU** và **Quạt GPU** ưu tiên ASUS WMI trên máy ASUS. Khi không có kênh tương ứng, StatFin tìm cảm biến RPM từ bo mạch chủ và GPU qua LibreHardwareMonitor. Khả năng đọc phụ thuộc từng mẫu máy, firmware và driver. Dòng RPM hiển thị riêng từng quạt được chọn. Giá trị 0 là quạt dừng, còn -- là thiếu dữ liệu. Khi nâng cấp phần cảm biến, Windows có thể yêu cầu xác nhận lại.

Bấm **−** hoặc **+** để thu phóng bảng nổi. Nút **Đặt lại** đưa kích thước về 100%. Ba công tắc điều khiển hiển thị, khóa vị trí và bấm xuyên. Nút **Góc trên phải** hiện bảng ở góc trên bên phải màn hình chính, giữ nguyên khóa vị trí và bấm xuyên. Nút **Đặt lại vị trí** đưa bảng về cùng góc và tắt cả hai tùy chọn.

Nút **×** hoặc **Ẩn xuống khay** chỉ ẩn cửa sổ chính. Nhấp biểu tượng chip xanh trong khay hệ thống hoặc mở lại ứng dụng để hiện cửa sổ. Chọn **Thoát** để đóng cả ứng dụng lẫn bảng nổi.

| Thao tác | Cách dùng |
|---|---|
| Chọn chỉ số | Nhấp phải biểu tượng ở khay hệ thống hoặc bảng khi mở khóa → **Thông số hiển thị** → chọn từng mục. Chọn **Hiện tất cả** để khôi phục. |
| Phóng to, thu nhỏ | Nhấp phải biểu tượng khay hệ thống → **Kích thước** → chọn 50% đến 200%. Khi mở khóa, giữ Ctrl và lăn chuột trên bảng. Mức ban đầu là 75%. Lựa chọn lưu trong `overlay-zoom.txt`. |
| Đổi vị trí | Tắt **Khóa vị trí** và **Bấm xuyên**, sau đó giữ chuột trái trên bảng rồi kéo. |
| Khóa vị trí | Nhấn Ctrl + Alt + P để bật hoặc tắt. Khi khóa, bảng vẫn nhận nhấp phải nếu bấm xuyên đang tắt. |
| Bật hoặc tắt bấm xuyên | Nhấn `Ctrl + Alt + L`. Khi bật, nền biến mất và chuột thao tác với cửa sổ bên dưới. |
| Ẩn hoặc hiện | Nhấn `Ctrl + Alt + H`. |
| Mở khóa bằng chuột | Tắt **Khóa vị trí** và **Bấm xuyên** trong cửa sổ chính. |
| Đặt lại vị trí hoặc thoát | Nhấp phải biểu tượng ở khay hệ thống hoặc bảng khi đang mở khóa. |

Bảng tự co theo các chỉ số đã chọn. Khi bỏ hết chỉ số của một dòng, dòng đó tự ẩn. Luôn giữ ít nhất một mục. Tùy chọn lưu trong `overlay-fields.txt` và chỉ áp dụng cho overlay. Các cảm biến vẫn được lấy mẫu mỗi giây.

Vị trí, trạng thái khóa và chế độ bấm xuyên được lưu trong `overlay-position.txt` cạnh tệp chạy. Nếu phím tắt bị ứng dụng khác chiếm, dùng menu khay hệ thống. Bảng dùng cửa sổ Win32, chưa kiểm tra game toàn màn hình độc quyền.

## Bản Terminal

Mở `target\release\hardware-monitor.exe` và dùng `Ctrl+C` để dừng.

```text
CPU   14%    75°C    3.79 GHz    24.1 W
GPU    0%    50°C     9.2 W
RAM   8.7 / 16 GB
VRAM  0.6 / 4 GB
```

## Nhịp cập nhật

`src/monitor.rs` lập lịch theo đồng hồ đơn điệu của hệ thống. Thời gian đọc cảm biến và in kết quả được tính vào chu kỳ một giây. Nếu máy tạm dừng hoặc một chu kỳ kéo dài, chương trình bỏ qua các mốc đã lỡ. Các cảm biến được đọc lần lượt. Nhiệt độ CPU là giá trị hợp lệ gần nhất từ tiến trình cảm biến. GPU và VRAM dùng chung một lần truy vấn thiết bị.

## Nhiệt độ và công suất CPU trên Windows

Bản chạy trực tiếp từ Cargo vẫn hỏi quyền cho `CpuTemperature.exe` mỗi lần. Bản cài đặt dùng tác vụ Windows để chạy riêng tiến trình này với quyền quản trị. Tiến trình dùng [LibreHardwareMonitorLib 0.9.6](https://www.nuget.org/packages/LibreHardwareMonitorLib/0.9.6) và driver PawnIO có sẵn trên máy để đọc nhiệt độ `Core (Tctl/Tdie)` và công suất `Package` (W) của Ryzen 7 6800HS. Ứng dụng Rust nhận giá trị qua kênh cục bộ. Sau khi đóng ứng dụng, tiến trình cảm biến tự thoát.

Trong lúc chờ, nếu từ chối UAC hoặc nếu không có dữ liệu hợp lệ trong 3 giây, dòng CPU hiện `--°C` và `-- W`. Các chỉ số khác vẫn cập nhật. Để bỏ qua yêu cầu UAC, chạy `StatFin.exe --no-cpu-temp` hoặc `overlay.exe --no-cpu-temp`.

## Các chỉ số khác

Khi nhận diện được hai GPU, thẻ GPU trong **Tổng quan** có bốn lựa chọn. **Tự động** ưu tiên NVIDIA qua NVML, sau đó là GPU có nhiều bộ nhớ chuyên dụng nhất. Hai nút có tên card chọn từng GPU. **Cả hai** hiển thị riêng GPU1, GPU2, VRAM1 và VRAM2 theo các mục đã tích. StatFin lưu chế độ trong `statfin-gpu.txt` và dùng Tự động nếu máy chỉ có một GPU. Cảm biến không có trên GPU thứ hai sẽ được bỏ qua. Các nút quạt vẫn điều khiển cảm biến quạt của máy.

StatFin dùng LibreHardwareMonitor cho GPU bổ sung và khi thiếu NVML. VRAM chỉ tính bộ nhớ dành riêng. Khi thiếu số đo tải trực tiếp, ứng dụng lấy mức tải cao nhất trong các bộ xử lý Direct3D. Khởi động lại ứng dụng sau khi cài driver mới.

RAM đang dùng bằng lượng RAM Windows có thể sử dụng trừ lượng còn khả dụng. Phần dành riêng cho phần cứng chỉ tính vào dung lượng đã lắp. Khi Windows không báo dung lượng đã lắp, ứng dụng dùng tổng RAM hệ điều hành có thể sử dụng. Mỗi GB trên màn hình tương ứng 1.024³ byte.

Trên Windows, ứng dụng lấy tải CPU từ `sysinfo` và ước tính xung nhịp từ tần số danh định nhân với `% Processor Performance` của Windows. Nếu thiếu bộ đếm này, ứng dụng dùng trung bình các tần số hợp lệ do `sysinfo` cung cấp. Giá trị dự phòng có thể giữ nguyên trên một số máy. Nếu thiếu dữ liệu, ứng dụng hiển thị `--`.

## Chạy trong PowerShell

```powershell
# Chạy trong thư mục gốc của dự án
cargo run --release --bin overlay
# Hoặc mở bản Terminal
cargo run --release --bin hardware-monitor
```

## Kiểm tra và biên dịch

Máy này đã có Rust, .NET SDK 10 và PawnIO. Khi biên dịch trên Windows, Cargo dùng `build.rs` để xuất chương trình đọc cảm biến từ thư mục `sensors` với phiên bản NuGet đã khóa. Nếu chép bản release sang thư mục khác, giữ nguyên thư mục `sensors` cạnh tệp chạy. Chương trình cảm biến cần .NET Runtime 10.

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

Mã nguồn nằm trong `src`. Cargo lưu kết quả biên dịch trong `target`. Hai tệp chạy nằm trong `target\release`.

## Kiểm tra bước 1.7

Xem [kết quả đo](BENCHMARK.md). Sau khi biên dịch bản release, chạy các lệnh sau từ thư mục dự án với PowerShell 7 trên Windows 11 có bộ đếm Process V2 và `nvidia-smi.exe`. Mỗi lệnh tạo một tệp CSV trong `target`.

```powershell
.\tools\measure.ps1 -Seconds 60
.\tools\measure.ps1 -Seconds 30 -NoCpuTemp -Csv target/without-temperature.csv
.\tools\measure.ps1 -Seconds 25 -NoCpuTemp -GpuPollMs 25 -Csv target/fast-reference.csv
```

## Thư viện hình nền

Mười ảnh nền nằm trong `packaging\wallpapers`. Bản cài lưu chúng trong thư mục `wallpapers` cạnh StatFin.exe. Khi chạy từ Cargo, app đọc trực tiếp từ `packaging\wallpapers` của repo.
