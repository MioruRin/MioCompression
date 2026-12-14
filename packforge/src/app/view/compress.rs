use super::*;
pub(in crate::app) fn compress_stem(app: &App) -> String {
    match (app.files.comp_inputs.len(), app.files.comp_inputs.first()) {
        (0, _) => "归档".to_string(),
        (1, Some(p0)) if p0.is_file() => engine::archive::base_stem(p0),
        (_, Some(p0)) => p0
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into()),
        _ => "archive".into(),
    }
}
