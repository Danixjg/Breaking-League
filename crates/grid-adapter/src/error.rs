use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum GridError {
    #[error("cannot open {path}: {source}")]
    Open {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("read error at line {line}: {source}")]
    Read {
        line: usize,
        #[source]
        source: std::io::Error,
    },
    #[error("bad envelope JSON at line {line}: {source}")]
    Json {
        line: usize,
        #[source]
        source: serde_json::Error,
    },
    #[error("bad seriesState JSON: {0}")]
    State(#[source] serde_json::Error),
    #[error("cannot read {path}: {source}")]
    Csv {
        path: PathBuf,
        #[source]
        source: csv::Error,
    },
    #[error("series {0} is not in series.csv")]
    UnknownSeries(String),
    #[error(transparent)]
    Champions(#[from] champions::ChampionsError),
    #[error("timelines are not implemented yet (specs/02-data.md task 6)")]
    TimelineNotImplemented,
}
