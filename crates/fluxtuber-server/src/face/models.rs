//! The model files of FluxTuber's own face tracking, kept in `face-models/` of the data folder.
//!
//! The streamer can fetch them with one press: FluxTuber downloads each file from OpenSeeFace's
//! repository at a fixed commit and keeps it only when its SHA-256 sum is the known one. They
//! can also copy the files from an OpenSeeFace they already have.

use std::path::{Path, PathBuf};

use serde::Serialize;

/// The commit of OpenSeeFace whose files FluxTuber knows.
const COMMIT: &str = "50c09741897010faad721a218b2bbe14ecad6251";

/// The largest file FluxTuber downloads; the exact landmark model is about 14 MB.
#[cfg(feature = "camera")]
const MOST_BYTES: usize = 32 * 1024 * 1024;

/// One file and whether it is ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct File {
    pub name: &'static str,
    pub ready: bool,
}

/// The files the camera needs, for the settings window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Files {
    /// Where they are kept.
    pub folder: PathBuf,
    pub files: Vec<File>,
    /// The quick landmark model and the face model are ready, so the camera can be used.
    pub ready: bool,
    /// The exact landmark model is ready too.
    pub exact_ready: bool,
    /// The gaze model is ready, so parts with a «погляд» can follow the eyes.
    pub gaze_ready: bool,
}

/// The folder of the model files in the data folder.
pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("face-models")
}

/// Which files are there.
#[cfg(feature = "camera")]
pub fn files(folder: &Path) -> Files {
    use fluxtuber_face::model;
    let files: Vec<File> = model::ALL
        .iter()
        .map(|k| File {
            name: k.file,
            ready: model::is_ready(folder, *k),
        })
        .collect();
    let ready = |k: model::Known| files.iter().any(|f| f.name == k.file && f.ready);
    Files {
        folder: folder.to_owned(),
        ready: ready(model::DETECTION) && ready(model::LANDMARKS_FAST),
        exact_ready: ready(model::DETECTION) && ready(model::LANDMARKS_EXACT),
        gaze_ready: ready(model::GAZE),
        files,
    }
}

/// Without the camera built in, there is nothing to fetch.
#[cfg(not(feature = "camera"))]
pub fn files(folder: &Path) -> Files {
    Files {
        folder: folder.to_owned(),
        files: Vec::new(),
        ready: false,
        exact_ready: false,
        gaze_ready: false,
    }
}

/// Where one file is downloaded from.
pub fn address(file: &str) -> String {
    format!("https://raw.githubusercontent.com/emilianavt/OpenSeeFace/{COMMIT}/models/{file}")
}

/// Downloads every file that is not ready yet. `exact` takes the larger landmark model too. An
/// English reason when one could not be had.
#[cfg(feature = "camera")]
pub async fn fetch(folder: &Path, exact: bool) -> Result<(), String> {
    use fluxtuber_face::model;
    tokio::fs::create_dir_all(folder)
        .await
        .map_err(|e| format!("cannot make {}: {e}", folder.display()))?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let mut wanted = vec![model::DETECTION, model::LANDMARKS_FAST, model::GAZE];
    if exact {
        wanted.push(model::LANDMARKS_EXACT);
    }
    for known in wanted {
        if model::is_ready(folder, known) {
            continue;
        }
        let response = client
            .get(address(known.file))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| format!("cannot download {}: {e}", known.file))?;
        if response
            .content_length()
            .is_some_and(|n| n > MOST_BYTES as u64)
        {
            return Err(format!("{} is larger than expected", known.file));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|e| format!("cannot download {}: {e}", known.file))?;
        if bytes.len() > MOST_BYTES {
            return Err(format!("{} is larger than expected", known.file));
        }
        if model::sha256_hex(&bytes) != known.sha256 {
            return Err(format!("{} is not the file FluxTuber knows", known.file));
        }
        let part = folder.join(format!("{}.part", known.file));
        tokio::fs::write(&part, &bytes)
            .await
            .map_err(|e| format!("cannot save {}: {e}", known.file))?;
        tokio::fs::rename(&part, folder.join(known.file))
            .await
            .map_err(|e| format!("cannot save {}: {e}", known.file))?;
    }
    Ok(())
}

#[cfg(not(feature = "camera"))]
pub async fn fetch(_folder: &Path, _exact: bool) -> Result<(), String> {
    Err("this FluxTuber was built without the camera".into())
}

#[cfg(all(test, feature = "camera"))]
mod tests {
    use super::*;

    #[test]
    fn an_empty_folder_is_not_ready_and_a_wrong_file_is_not_taken() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { panic!("temp") };
        let f = files(dir.path());
        assert!(!f.ready && !f.exact_ready);
        assert_eq!(f.files.len(), 4);
        let _ = std::fs::write(dir.path().join("lm_model0_opt.onnx"), b"not a model");
        assert!(!files(dir.path()).files.iter().any(|f| f.ready));
    }

    #[test]
    fn files_come_from_one_known_commit() {
        assert_eq!(
            address("lm_model0_opt.onnx"),
            format!(
                "https://raw.githubusercontent.com/emilianavt/OpenSeeFace/{COMMIT}/models/lm_model0_opt.onnx"
            )
        );
    }
}
