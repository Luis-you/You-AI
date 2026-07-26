# ADR-0005：存储采用 SQLCipher + FTS5 + `sqlite-vec` 静态扩展

- 状态：已接受
- 日期：2026-07-26
- 来源任务：P0-007

## 背景

长期记忆需要单一事实源数据库，支持加密、全文检索、向量最近邻和版本化迁移，且必须能在 Windows Tauri 打包环境静态链接（B-007 风险项）。派生索引（FTS、向量）必须可从事实数据重建。

## 决策

- 固定 `rusqlite 0.40.1` 的 `bundled-sqlcipher-vendored-openssl` 构建：SQLCipher 加密的 SQLite 是唯一事实源，启用 WAL 与版本化迁移。
- 固定 `sqlite-vec 0.1.9`，通过静态 auto-extension 注册，不加载外部 DLL。
- 事实表与 vec0 向量索引分离；向量是可丢弃的派生数据，重建时删除 vec0 表并从已提交事实批量重写。
- 正式数据库 key 必须随机生成并经当前 Windows 用户 DPAPI 包装；PoC 固定 key 仅允许存在于 `#[cfg(test)]` 测试代码。
- 全文检索使用 FTS5；`unicode61` 分词器仅验证了英文关键词能力。

## 实测证据

`scripts/run-p0-007-storage-poc.ps1` 与 `cargo test --locked`（3/3）通过，覆盖：

- SQLCipher `cipher_version` 查询；错误 key 拒绝读取（`hmac check failed` 为预期负向验证）；加密后的数据库文件不含中文样本明文。
- WAL、FTS5、版本化迁移与失败迁移回滚。
- vec0 向量写入、最近邻查询、删除后从事实表重建向量索引。
- `-BuildTauri` 在隔离 Cargo 目标目录完成 Tauri debug `--no-bundle` 链接，生成 `you-ai.exe`，证明 Windows 打包兼容（B-007 解除）。

## 被拒替代方案

- **`sqlite-vec` 以外部 DLL 加载**：增加打包分发和路径安全负担；静态 auto-extension 已验证可行。
- **独立向量数据库或图数据库**：违反 YAGNI 与"索引可重建"原则；10 万事件规模下 SQLite 方案未见瓶颈证据。
- **N.E.K.O 式 JSON 多文件存储**：无事务、无加密、冲突与删除语义弱，参考评审已明确不复制。
- **应用层自制加密**：SQLCipher 是成熟方案，自制加密审计成本不可接受。

## 后果与剩余风险

- FTS5 `unicode61` 不提供中文分词；中文记忆检索必须在阶段 3 单独设计分词或查询扩展策略并加入评测，不得把英文关键词命中当作中文全文检索完成。
- 正式存储仓储、记忆 schema、DPAPI key 生命周期和备份均未实现，属于阶段 3。
- vendored OpenSSL 的 Windows debug 链接有 `LNK4099`（缺 `ossl_static.pdb`）警告：不影响构建和运行，但库对象不带调试符号。
