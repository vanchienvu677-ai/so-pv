//! 错误构造工具：统一把字段级问题映射为 `invalid-input`，让宿主表单能高亮到具体字段。

use crate::craft::plugin::types::{CommandFailure, FieldFailure, PluginError};

pub fn invalid(field: impl Into<String>, reason: impl Into<String>) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.into(),
        reason: reason.into(),
    })
}

pub fn failed(command: &str, reason: impl Into<String>) -> PluginError {
    PluginError::CommandFailed(CommandFailure {
        command: command.to_string(),
        reason: reason.into(),
    })
}
