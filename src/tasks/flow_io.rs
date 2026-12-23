// FlowIO capabilities belong to the host invocation. The plan references
// names only. It cannot construct paths or promote a read to a write.
use super::*;
use std::path::PathBuf;

pub(super) struct Grants(HashMap<String, (&'static str, PathBuf)>);
impl Grants {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut grants = HashMap::new();
        let mut has_output = false;
        for pair in args.chunks(2) {
            let [flag, binding] = pair else {
                return Err(USAGE.into());
            };
            let (name, file) = binding.split_once('=').ok_or(USAGE)?;
            if file.is_empty() || name.is_empty() {
                return Err(USAGE.into());
            }
            let kind = match flag.as_str() {
                "--read" => "FlowIO.read",
                "--create" if !has_output => {
                    has_output = true;
                    "FlowIO.create"
                }
                "--create" => return Err("Only one FlowIO output grant is supported".into()),
                _ => return Err(USAGE.into()),
            };
            if grants
                .insert(name.to_owned(), (kind, PathBuf::from(file)))
                .is_some()
            {
                return Err(format!("Duplicate FlowIO grant for {name}"));
            }
        }
        Ok(Self(grants))
    }
    pub fn take(&mut self, name: &str, kind: &str) -> Result<PathBuf, String> {
        match self.0.remove(name) {
            Some((allowed, path)) if allowed == kind => Ok(path),
            _ => Err(format!(
                "Permission denied: {kind} requires an explicit matching grant for {name}"
            )),
        }
    }
    pub fn finish(self) -> Result<(), String> {
        if let Some(name) = self.0.keys().min() {
            return Err(format!("Unused FlowIO grant for {name}"));
        }
        Ok(())
    }
}

pub(super) fn read_text(path: &Path) -> Result<Vec<u8>, String> {
    if !std::fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .is_file()
    {
        return Err("FlowIO.read requires a regular file".into());
    }
    let bytes = read(path, MAX_INPUT)?;
    std::str::from_utf8(&bytes).map_err(|_| "FlowIO.read requires UTF-8 text")?;
    Ok(bytes)
}

pub(super) fn create(path: &Path, data: &[u8]) -> Result<(), String> {
    std::str::from_utf8(data).map_err(|_| "FlowIO.create requires UTF-8 text")?;
    let mut file = std::fs::File::create_new(path)
        .map_err(|e| format!("FlowIO.create {}: {e}", path.display()))?;
    file.write_all(data)
        .and_then(|_| file.flush())
        .map_err(|e| format!("FlowIO.create {}: {e}", path.display()))
}
