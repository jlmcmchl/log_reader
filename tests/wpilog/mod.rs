use std::path::Path;

pub struct Writer {
    pub buf: Vec<u8>,
    next: u32,
}

impl Writer {
    pub fn new(extra_header: &str) -> Writer {
        let mut buf = b"WPILOG\x00\x01".to_vec();
        buf.extend(lp(extra_header.as_bytes()));
        Writer { buf, next: 1 }
    }

    pub fn append(&mut self, entry: u32, micros: u64, data: &[u8]) {
        self.buf.push(0x7f);
        self.buf.extend(entry.to_le_bytes());
        self.buf.extend((data.len() as u32).to_le_bytes());
        self.buf.extend(micros.to_le_bytes());
        self.buf.extend(data);
    }

    pub fn start(&mut self, name: &str, ty: &str, meta: &str) -> u32 {
        let id = self.next;
        self.next += 1;
        self.control(0, id, &[name, ty, meta]);
        id
    }

    pub fn set_metadata(&mut self, id: u32, meta: &str) {
        self.control(2, id, &[meta]);
    }

    pub fn finish(&mut self, id: u32) {
        self.control(1, id, &[]);
    }

    fn control(&mut self, kind: u8, id: u32, strs: &[&str]) {
        let mut d = vec![kind];
        d.extend(id.to_le_bytes());
        strs.iter().for_each(|s| d.extend(lp(s.as_bytes())));
        self.append(0, 0, &d);
    }
}

pub fn lp(s: &[u8]) -> Vec<u8> {
    [&(s.len() as u32).to_le_bytes()[..], s].concat()
}

pub fn save(name: &str, bytes: &[u8]) -> String {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_str().unwrap().to_string()
}
