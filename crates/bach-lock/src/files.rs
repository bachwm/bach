use std::io;
use std::path::Path;

pub fn whole(path: &Path, most: usize) -> io::Result<Vec<u8>> {
    let bytes = bach_file::whole(path, most)?;
    if bytes.len() > most {
        let mega = most >> 20;
        return Err(io::Error::other(format!("it is larger than {mega} MiB")));
    }
    Ok(bytes)
}
