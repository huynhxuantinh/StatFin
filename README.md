# StatFin

Performance at a glance

Ứng dụng Rust cho Windows để theo dõi CPU, GPU, RAM và VRAM.

## Bản cài đặt cho Windows x64

Chạy `StatFin-Setup-x64.exe`. Trên máy này, bản cài đặt nằm ở `D:\Rust\apps\HardwareMonitor`. Mở **StatFin** từ Desktop hoặc Start. Khi đăng nhập, lối tắt Startup chạy `StatFin.exe --startup`, chỉ hiện bảng nổi và biểu tượng khay. Cửa sổ chính mở khi nhấp vào biểu tượng hoặc mở lại app. Để tắt tự chạy, mở `shell:startup` bằng Win + R rồi bỏ lối tắt StatFin. Gỡ ứng dụng từ mục ứng dụng đã cài của Windows.

Trên máy Windows x64 khác, dùng bộ cài đầy đủ. Khi mở lần đầu bằng tài khoản thuộc nhóm quản trị viên, chọn **Yes** cho `StatFin-Sensors.exe`. Bộ cài này kèm .NET 10 và đặt phần cảm biến trong `Program Files\Hardware Monitor Sensors`. Tác vụ Windows gắn với tài khoản đang xác nhận trên máy đó. Dùng chính tài khoản này để chạy app. Nếu phải nhập thông tin của một tài khoản quản trị khác, app có thể không dùng được tác vụ đó. Máy cần driver PawnIO và cảm biến tương thích để đọc °C và W của CPU.

Mỗi lần mở, app yêu cầu tác vụ **Hardware Monitor - CPU** đọc cảm biến. Nếu thiếu tác vụ hoặc thành phần cảm biến, app sẽ xin quyền thiết lập lại. Nếu tác vụ đã bị vô hiệu hóa, app giữ nguyên trạng thái đó. Để gỡ hoàn toàn, thoát app rồi gỡ cả **StatFin** và **Hardware Monitor Sensors** trong phần ứng dụng đã cài của Windows từ tài khoản đã thiết lập.

Để tạo lại bộ cài, dùng PowerShell 7 chạy `.\tools\package.ps1` với Rust, Windows SDK, .NET SDK 10 và Inno Setup 7 (ISCC.exe trong PATH hoặc `target\packaging\inno`). Tệp xuất là `target\packaging\StatFin-Setup-x64.exe`.

## Giao diện

Mục **Giao diện** có hai thẻ. Mọi lựa chọn được lưu tự động trên máy.

- **Hình nền**: ba nền có sẵn (Cực quang, Hoàng hôn, Sương mù), mười ảnh đóng gói kèm app và nút **Nhập ảnh** để chọn ảnh từ máy (JPG, PNG, WebP, BMP). StatFin căn giữa và cắt phần thừa để ảnh phủ cửa sổ.
- **Tùy chỉnh**: chế độ sáng, tối hoặc theo Windows, màu chủ đề, phông chữ, độ tối (hoặc độ sáng) của nền và độ đậm của thẻ, kèm khung xem trước. **Về mặc định** khôi phục giao diện ban đầu.

App lưu lựa chọn và đường dẫn ảnh trong `statfin-theme.txt` cạnh tệp chạy. Nếu đổi tên hoặc di chuyển ảnh riêng, hãy chọn lại. Nền chỉ áp dụng cho cửa sổ chính. Bảng nổi vẫn trong suốt.

## Cửa sổ chính và bảng nổi

Khi chạy từ mã nguồn, mở `target\release\overlay.exe` để xem cửa sổ StatFin trên thanh tác vụ. Các ô cập nhật mỗi giây. Nhấp vào từng ô để chọn thông số hiện trên bảng nổi. Dấu tích cho biết chỉ số đang bật. Bên phải là bản xem trước, tự thu nhỏ nếu bảng vượt quá khung. Các thanh màu hiển thị mức sử dụng CPU, GPU, RAM và VRAM. Nút **Hiện tất cả** chọn lại cả 12 chỉ số.

**Pin · Sạc / xả** hiển thị công suất ròng tại pin. Dấu + là đang sạc, dấu - là đang xả, 0 W là pin nghỉ. Công suất này khác công suất đầu vào của bộ sạc. **Quạt CPU** và **Quạt GPU** dùng dữ liệu ASUS WMI trên máy tương thích. Dòng RPM hiển thị riêng từng quạt được chọn. Giá trị 0 là quạt dừng, còn -- là thiếu dữ liệu. Bản cập nhật từ 0.2 cần xác nhận một lần để nâng cấp phần cảm biến.

Bấm **−** hoặc **+** để thu phóng bảng nổi. Nút **Đặt lại** đưa kích thước về 100%. Ba công tắc điều khiển hiển thị, khóa vị trí và bấm xuyên. Nút **Góc trên phải** hiện bảng ở góc trên bên phải màn hình chính, giữ nguyên khóa vị trí và bấm xuyên. Nút **Đặt lại vị trí** đưa bảng về cùng góc và tắt cả hai tùy chọn.

Nút **×** hoặc **Ẩn xuống khay** chỉ ẩn cửa sổ chính. Nhấp biểu tượng chip xanh trong khay hệ thống hoặc mở lại ứng dụng để hiện cửa sổ. Chọn **Thoát** để đóng cả ứng dụng lẫn bảng nổi.

| Thao tác | Cách dùng |
|---|---|
| Chọn chỉ số | Nhấp phải biểu tượng ở khay hệ thống hoặc bảng khi mở khóa → **Thông số hiển thị** → chọn từng mục. Chọn **Hiện tất cả** để khôi phục. |
| Phóng to, thu nhỏ | Nhấp phải biểu tượng khay hệ thống → **Kích thước** → chọn 50% đến 200%. Khi mở khóa, giữ Ctrl và lăn chuột trên bảng. Mức 100% là mặc định. Lựa chọn lưu trong `overlay-zoom.txt`. |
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

GPU hiển thị mức tải, nhiệt độ và công suất của card NVIDIA đầu tiên (chỉ số 0). VRAM hiển thị lượng bộ nhớ đồ họa chuyên dụng đang dùng và tổng dung lượng. Ứng dụng đọc trực tiếp qua NVML của driver NVIDIA. Trên Windows, ứng dụng tìm `nvml.dll` trong thư mục `System32`. Nếu không đọc được chỉ số nào, ứng dụng hiện `--` ở vị trí đó và tiếp tục cập nhật các chỉ số còn lại. Nếu driver chưa hoạt động lúc mở ứng dụng, hãy mở lại sau khi driver sẵn sàng.

RAM đang dùng bằng lượng RAM Windows có thể sử dụng trừ lượng còn khả dụng. Phần dành riêng cho phần cứng chỉ tính vào dung lượng đã lắp. Khi Windows không báo dung lượng đã lắp, ứng dụng dùng tổng RAM hệ điều hành có thể sử dụng. Mỗi GB trên màn hình tương ứng 1.024³ byte.

Trên Windows, ứng dụng lấy tải CPU từ `sysinfo` và ước tính xung nhịp từ tần số danh định nhân với `% Processor Performance` của Windows. Nếu thiếu bộ đếm này, ứng dụng dùng trung bình các tần số hợp lệ do `sysinfo` cung cấp. Giá trị dự phòng có thể giữ nguyên trên một số máy. Nếu thiếu dữ liệu, ứng dụng hiển thị `--`.

## Chạy trong PowerShell

```powershell
Set-Location D:\Rust\projects\hardware-monitor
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
