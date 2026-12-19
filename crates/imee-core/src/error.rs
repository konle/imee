use std::path::PathBuf;

/// Errors are deliberately written for end users: every failure names the path,
/// file or engine call that needs attention instead of hiding it in a generic I/O error.
#[derive(Debug, thiserror::Error)]
pub enum ImeeError {
    #[error("无法读取或写入文件 {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("配置文件格式错误：{0}")]
    Config(String),
    #[error("YAML 解析失败（{path}）：{message}")]
    Yaml { path: PathBuf, message: String },
    #[error("找不到万象词库目录：{0}")]
    WanxiangMissing(PathBuf),
    #[error("该目录不是有效的万象 / Rime 方案目录：{path}\n{reason}")]
    WanxiangInvalid { path: PathBuf, reason: String },
    #[error(
        "找不到 Rime 引擎：{0}\n可通过设置 engine_path 或环境变量 IMEE_RIME_DLL 手动指定 rime.dll。"
    )]
    RimeMissing(String),
    #[error("Rime 引擎调用失败：{0}")]
    Rime(String),
    #[error("引擎服务通信失败：{0}")]
    Ipc(String),
    #[error("当前没有部署可用的 Rime 方案，请先在设置中选择万象词库路径并点击「部署」。")]
    NotDeployed,
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, ImeeError>;

pub trait IoContext<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        let path = path.into();
        self.map_err(|source| ImeeError::Io {
            path: path.clone(),
            source,
        })
    }
}
