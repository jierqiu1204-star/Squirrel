# Proposal

## Why

已有产品规格，项目还需要可运行的 `squ`，让用户在终端里管理各 Agent 已安装的 Skill。

## What Changes

- 实现五项菜单、目录清单、来源发现和用户选定的文件操作。
- 通过临时安装目录和可重复的远程样例验证操作结果。

## Capabilities

按既有 [skill-manager 规格](../../specs/skill-manager/spec.md) 实施。

## Impact

新增 Rust 可执行程序。程序使用用户级 Skill 目录，并在用户目录保存来源和更新基准。
