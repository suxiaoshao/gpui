# feiwen-data

数据库、小说数据模型、查询和目录服务。应用通过 `init_store` 注入数据库路径。
数据库和目录分别由应用级 GPUI 实体持有，各自管理任务和数据生命周期。

```sh
cargo test -p feiwen-data
```
