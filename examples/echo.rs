use std::io::{self, Read, Write};
fn main() -> io::Result<()> {
    let mut data = [0; 4096];
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    loop {
        let n = input.read(&mut data)?;
        if n == 0 {
            return Ok(());
        }
        out.write_all(&data[..n])?;
        out.flush()?;
    }
}
