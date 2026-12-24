//! osu! replay (`.osr`) reader, limited to what taiko analysis needs.

use crate::judge::{Press, Zone};
use anyhow::{Context, Result, bail, ensure};

#[derive(Debug, Clone)]
pub struct Replay {
    pub mode: u8,
    pub version: i32,
    pub beatmap_md5: String,
    pub great: u16,
    pub ok: u16,
    pub miss: u16,
    pub mods: u32,
    pub presses: Vec<Press>,
    /// .NET ticks (100 ns since year 1).
    pub ticks: i64,
}

struct Rd<'a>(&'a [u8]);

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(self.0.len() >= n, "replay is truncated");
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into()?))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into()?))
    }
    fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into()?))
    }
    fn string(&mut self) -> Result<String> {
        match self.u8()? {
            0 => Ok(String::new()),
            0x0b => {
                let (mut len, mut shift) = (0usize, 0);
                loop {
                    let b = self.u8()?;
                    len |= ((b & 0x7f) as usize) << shift;
                    if b & 0x80 == 0 {
                        break;
                    }
                    shift += 7;
                    ensure!(shift < 32, "bad string length");
                }
                Ok(String::from_utf8_lossy(self.take(len)?).into_owned())
            }
            _ => bail!("bad string marker"),
        }
    }
}

pub fn parse(bytes: &[u8]) -> Result<Replay> {
    let mut r = Rd(bytes);
    let mode = r.u8()?;
    let version = r.i32()?;
    let beatmap_md5 = r.string()?;
    let (_player, _md5) = (r.string()?, r.string()?);
    let (great, ok, _n50, _geki, _katu, miss) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?, r.u16()?, r.u16()?);
    let (_score, _combo, _perfect) = (r.i32()?, r.u16()?, r.u8()?);
    let mods = r.i32()? as u32;
    let _life = r.string()?;
    let ticks = r.i64()?;
    let len = r.i32()?.max(0) as usize;
    ensure!(mode == 1, "not a taiko replay");
    let mut data = std::io::Cursor::new(r.take(len)?);
    let mut raw = Vec::new();
    lzma_rs::lzma_decompress(&mut data, &mut raw).ok().context("replay data is not valid LZMA")?;
    let text = String::from_utf8_lossy(&raw);

    // Buttons: Left1=1 left Don, Right1=2 left Ka, Left2=4 right Don, Right2=8 right Ka.
    const BITS: [(u32, Zone); 4] = [(1, Zone::LeftDon), (2, Zone::LeftKa), (4, Zone::RightDon), (8, Zone::RightKa)];
    let (mut time, mut prev, mut presses) = (0f64, 0u32, Vec::new());
    for frame in text.split(',') {
        let f: Vec<&str> = frame.split('|').collect();
        if f.len() < 4 || f[0] == "-12345" {
            continue;
        }
        time += f[0].parse::<f64>().unwrap_or(0.0);
        let b = f[3].parse::<f64>().unwrap_or(0.0) as u32;
        for (bit, zone) in BITS {
            if b & bit != 0 && prev & bit == 0 {
                presses.push(Press { time, zone });
            }
        }
        prev = b;
    }
    Ok(Replay { mode, version, beatmap_md5, great, ok, miss, mods, presses, ticks })
}
