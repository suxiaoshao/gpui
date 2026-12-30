# http-client-core

纯 HTTP 执行输入、传输、错误、响应捕获、解码和原始数据。无 GPUI、Fluent 或 feature 依赖。ResponseData 经 Arc 共享；临时存储及读取租约保持原有所有权。

传输层关闭 reqwest 的自动解压并保留显式 `Accept-Encoding`。响应按原始字节捕获，预览由核心按 `Content-Encoding` 解码并执行解码后的大小上限。保存原始响应仍使用捕获的数据。

```sh
cargo test -p http-client-core
```
