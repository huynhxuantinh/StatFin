# Hardware Monitor · Kết quả kiểm tra bước 1.7

**16/12/2026 · Windows · Ryzen 7 6800HS, 16 luồng · RTX 3050 Laptop 4 GB · RAM 16 GB**

Bản release đạt mục tiêu CPU dưới 1% trong 60 giây theo dõi sau khi khởi động. Với mục tiêu RAM dưới 50 MB, bộ nhớ riêng đạt yêu cầu. Tổng bộ nhớ thường trú của hai tiến trình vượt mức này. Phép cộng có thể tính trùng các trang bộ nhớ dùng chung.

## Tài nguyên dùng khi bật nhiệt độ CPU

| Tiến trình | CPU trung bình | RAM riêng trung bình | RAM thường trú trung bình |
|---|---:|---:|---:|
| hardware-monitor.exe | 0,003% | 18,92 MiB | 40,51 MiB |
| CpuTemperature.exe | 0,036% | 7,37 MiB | 33,92 MiB |
| **Cộng hai tiến trình** | **0,039%** | **26,29 MiB** | **74,44 MiB** |
| Cao nhất trong một mẫu của tổng | 0,684% | 32,61 MiB | 80,89 MiB |

Khi tắt cảm biến CPU bằng `--no-cpu-temp` trong lượt đo riêng 30 giây, ứng dụng dùng trung bình 17,80 MiB RAM riêng và 28,73 MiB RAM thường trú. Lượt này chạy ở thời điểm khác nên chênh lệch có thể gồm cả ảnh hưởng của các thư viện Windows được nạp lúc yêu cầu quyền quản trị.

**Nhịp cập nhật** trung bình 999,97 ms, từ 997,97 đến 1.002,29 ms. Cả 60 mẫu đều có đủ bốn dòng và nhiệt độ CPU.

## Độ khớp với Windows và NVIDIA

Bảng dùng trị tuyệt đối của chênh lệch giữa số hiển thị và số tham chiếu trong lượt 60 giây. Nhiều giá trị trên màn hình đã được làm tròn.

| Chỉ số | Chênh lệch trung bình | Lớn nhất | Nguồn đối chiếu |
|---|---:|---:|---|
| Tải CPU | 1,03 điểm % | 7,64 điểm % | Windows, % Processor Time |
| Xung CPU ước tính | 0,0028 GHz | 0,011 GHz | Tính lại từ % Processor Performance và 3.194 MHz |
| RAM đang dùng | 0,029 GiB | 0,050 GiB | RAM Windows sử dụng được trừ Available Bytes |
| Tải GPU | 0,28 điểm % | 17 điểm % | nvidia-smi, 59/60 mẫu trùng |
| Nhiệt độ GPU | 0,017°C | 1°C | nvidia-smi, 59/60 mẫu trùng |
| Công suất GPU | 0,026 W | 0,090 W | nvidia-smi |
| VRAM đang dùng | 0,016 GiB | 0,043 GiB | nvidia-smi |
| Tổng RAM và VRAM | 0 | 0 | Windows và nvidia-smi |

**Tải CPU.** Ứng dụng tính 100 trừ % Idle Time. Khi đối chiếu thêm 25 mẫu với cách tính này trên Windows, cả 25 đều khớp sau khi làm tròn. Độ lệch trung bình 0,275 điểm phần trăm, lớn nhất 0,494. Hai bộ đếm Windows cho kết quả khác nhau trong cùng khoảng đo.

**Nhiệt độ CPU.** LibreHardwareMonitor báo 55–79°C từ cảm biến Core (Tctl/Tdie). Đã xác nhận dữ liệu liên tục và kiểm thử phép làm tròn. Chưa có thiết bị đo độc lập để xác nhận độ chính xác tuyệt đối. Kết quả xung CPU cũng chỉ kiểm chứng phép tính từ bộ đếm Windows.

**Tải GPU.** Lượt chính ghép từng mẫu với thời điểm gần nhất của nvidia-smi, cách tối đa 54 ms. Mẫu lệch nhiều nhất ghi nhận 19% và 2%, cách nhau 49 ms. Lượt kiểm tra bổ sung rút khoảng cách tối đa xuống 15 ms và có 24/25 mẫu trùng, mẫu còn lại lệch 6 điểm phần trăm. Các lần đọc không hoàn toàn đồng thời.

## Cách đo và giới hạn

- Công cụ `tools/measure.ps1` chạy bản release, chờ cảm biến sẵn sàng, bỏ bốn mẫu khởi động rồi đọc đầu ra mỗi giây. Bản đo không tính cửa sổ Terminal, PowerShell hay nvidia-smi vào hai tiến trình ứng dụng.
- Bộ đếm Windows Process V2 đo thời gian CPU theo từng PID, chia cho thời gian thực và 16 luồng logic. RAM riêng là Working Set - Private. RAM thường trú là Working Set, bao gồm trang dùng chung. 1 MiB bằng 1.048.576 byte.
- Ba lượt đo trong điều kiện sử dụng máy hiện tại, không chạy thử tải nặng hoặc theo dõi rò rỉ bộ nhớ dài hạn. Cả 21 kiểm thử Rust đều đạt. Đã kiểm tra định dạng, Clippy và biên dịch bản release.
- Tệp số liệu có 115 dòng. Cột Run phân biệt lượt đầy đủ (full), tắt cảm biến (no-temp) và đối chiếu nhanh (fast-reference). WindowsBusyPct chỉ có trong lượt cuối. Giá trị -- trong CpuC biểu thị đã tắt cảm biến. SmiOffsetMs là thời điểm nvidia-smi trừ thời điểm nhận bốn dòng.
