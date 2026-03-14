use std::ops::RangeBounds;

pub const MAGIC_BYTES: [u8; 4] = [b'C', b'T', b'A', b'S'];

pub const HEADER_SIZE: usize = 0x400;
pub const PADDING_SIZE_V1_4: usize = 1008;

/* TODO: parse this
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ButtonPress {
    pub held: bool,
    pub pressed: bool,
    pub released: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerInput {
    pub up: ButtonPress,
    pub down: ButtonPress,
    pub left: ButtonPress,
    pub right: ButtonPress,
    pub action1: ButtonPress,
    pub action2: ButtonPress,
    pub start_pressed: bool,
}
*/

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerInput(pub u32);

impl PlayerInput {
    // TODO: verify
    pub fn from_bytes(slice: [u8; 4]) -> Result<Self, ()> {
        Ok(PlayerInput(u32::from_le_bytes(slice)))
    }

    pub fn to_bytes(&self) -> [u8; 4] {
        self.0.to_le_bytes()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Input {
    pub p1: PlayerInput,
    pub p2: PlayerInput,
}

impl Input {
    // TODO: verify
    pub fn from_bytes(slice: [u8; 8]) -> Result<Self, ()> {
        let (p1, slice) = slice.split_first_chunk::<4>().unwrap();
        let p1 = PlayerInput::from_bytes(*p1)?;
        let (p2, _) = slice.split_first_chunk::<4>().unwrap();
        let p2 = PlayerInput::from_bytes(*p2)?;
        Ok(Self { p1, p2 })
    }

    pub fn to_bytes(&self) -> [u8; 8] {
        let mut output = [0u8; 8];
        let (p1, p2) = output.split_at_mut(4);
        p1.copy_from_slice(&self.p1.to_bytes());
        p2.copy_from_slice(&self.p2.to_bytes());
        output
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct Randomize {
    pub frame: u32,
    pub seed: f64,
}

impl Randomize {
    // TODO: verify
    pub fn from_bytes(slice: [u8; 12]) -> Result<Self, ()> {
        let (frame, slice) = slice.split_first_chunk::<4>().unwrap();
        let frame = u32::from_le_bytes(*frame);
        let (seed, _) = slice.split_first_chunk::<8>().unwrap();
        let seed = f64::from_le_bytes(*seed);
        Ok(Self { frame, seed })
    }

    pub fn to_bytes(&self) -> [u8; 12] {
        let mut output = [0u8; 12];
        let (frame, seed) = output.split_at_mut(4);
        frame.copy_from_slice(&self.frame.to_le_bytes());
        seed.copy_from_slice(&self.seed.to_le_bytes());
        output
    }
}

#[derive(Debug)]
pub enum CtasParseError {
    InsufficientLength(usize),
    BadMagicNumber([u8; 4]),
    UnsupportedVersion(u32),
    BadInputLength(i32),
    BadRandomizeLength(i32),
    BodyLengthMismatch { expected: usize, actual: usize },
    RandomizeUnsorted { read: Vec<Randomize> },
    BadPadding,

    // TODO
    BadInput(()),
    BadRandomize(()),
}

#[derive(Clone, Debug, PartialEq, PartialOrd)]
pub struct Ctas {
    version_number: u32,
    inputs: Vec<Input>,
    randomizes: Vec<Randomize>,
}

impl Ctas {
    pub fn from_bytes(slice: &[u8]) -> Result<Self, CtasParseError> {
        use CtasParseError::*;

        if slice.len() < HEADER_SIZE {
            return Err(InsufficientLength(slice.len()));
        }

        // Magic number
        let (magic, slice) = slice.split_first_chunk::<4>().unwrap();
        if magic != &MAGIC_BYTES {
            return Err(BadMagicNumber(*magic));
        }
        // Version
        let (version_number, slice) = slice.split_first_chunk::<4>().unwrap();
        let version_number = u32::from_le_bytes(*version_number);
        if ![3].contains(&version_number) {
            return Err(UnsupportedVersion(version_number));
        }
        // Number of inputs
        let (num_inputs, slice) = slice.split_first_chunk::<4>().unwrap();
        let num_inputs = i32::from_le_bytes(*num_inputs);
        let Ok(num_inputs) = usize::try_from(num_inputs) else {
            return Err(BadInputLength(num_inputs));
        };
        // Number of randomizes
        let (num_randomizes, slice) = slice.split_first_chunk::<4>().unwrap();
        let num_randomizes = i32::from_le_bytes(*num_randomizes);
        let Ok(num_randomizes) = usize::try_from(num_randomizes) else {
            return Err(BadInputLength(num_randomizes));
        };
        // Padding
        let (padding, slice) = slice.split_first_chunk::<PADDING_SIZE_V1_4>().unwrap();
        if padding.iter().any(|byte| byte != &0) {
            return Err(BadPadding);
        }

        // Check body length
        let expected_length = 8 * num_inputs + 12 * num_randomizes;
        if expected_length != slice.len() {
            return Err(BodyLengthMismatch {
                expected: expected_length,
                actual: slice.len(),
            });
        }

        // Body
        let (inputs, randomizes) = slice.split_at(8 * num_inputs);
        let inputs = match inputs
            .chunks(8)
            .take(num_inputs)
            .map(|bytes| Input::from_bytes(bytes.try_into().unwrap()))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(inputs) => inputs,
            Err(e) => {
                return Err(BadInput(e));
            }
        };
        let randomizes = match randomizes
            .chunks(12)
            .take(num_randomizes)
            .map(|bytes| Randomize::from_bytes(bytes.try_into().unwrap()))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(randomizes) => randomizes,
            Err(e) => {
                return Err(BadInput(e));
            }
        };

        // Ok
        Ok(Self {
            version_number,
            inputs,
            randomizes,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut output = vec![];

        // header
        output.extend(MAGIC_BYTES);
        output.extend(self.version_number.to_le_bytes());
        let num_inputs = i32::try_from(self.inputs.len()).unwrap();
        output.extend(num_inputs.to_le_bytes());
        let num_randomizes = i32::try_from(self.randomizes.len()).unwrap();
        output.extend(num_randomizes.to_le_bytes());
        output.extend([0; PADDING_SIZE_V1_4]);

        // body
        for input in &self.inputs {
            output.extend(input.to_bytes());
        }
        for randomize in &self.randomizes {
            output.extend(randomize.to_bytes());
        }

        output
    }

    pub fn num_inputs(&self) -> usize {
        self.inputs.len()
    }

    pub fn add_empty_frames(&mut self, amount: usize) {
        self.inputs.extend(vec![Input::default(); amount]);
    }

    pub fn slice(&mut self, range: impl RangeBounds<usize>) {
        use std::ops::Bound::*;
        let start = u32::try_from(match range.start_bound() {
            Included(s) => *s,
            Excluded(s) => *s + 1,
            Unbounded => 0,
        })
        .unwrap();

        self.randomizes = self
            .randomizes
            .iter()
            .filter_map(|rand| {
                if range.contains(&usize::try_from(rand.frame).unwrap()) {
                    Some(Randomize {
                        frame: rand.frame - start,
                        seed: rand.seed,
                    })
                } else {
                    None
                }
            })
            .collect();
        self.inputs = self.inputs.drain(range).collect();
    }

    pub fn append(&mut self, other: Self) {
        let self_frames = u32::try_from(self.num_inputs()).unwrap();

        self.inputs.extend(other.inputs);
        for other_randomize in other.randomizes {
            self.randomizes.push(Randomize {
                frame: other_randomize.frame + self_frames,
                seed: other_randomize.seed,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WIP of Kick Club TAS made in Game v1.8.9 and CoffeeTools v1.4
    #[test]
    fn test_io_v1_4() {
        let bytes = std::fs::read("test-movies/kickclub-1-4.ctas").unwrap();
        let ctas = Ctas::from_bytes(&bytes).unwrap();
        assert_eq!(ctas.version_number, 3);
        assert_eq!(ctas.num_inputs(), 2045);
        assert_eq!(ctas.randomizes[0].frame, 0);
        assert_eq!(ctas.randomizes[1].frame, 811);
        assert!(ctas.to_bytes() == bytes);
    }

    #[test]
    fn test_manipulate() {
        let bytes = std::fs::read("test-movies/kickclub-1-4.ctas").unwrap();

        let mut ctas = Ctas::from_bytes(&bytes).unwrap();
        ctas.slice(120..);
        assert_eq!(ctas.randomizes.len(), 1);
        assert_eq!(ctas.randomizes[0].frame, 811 - 120);

        let mut ctas = Ctas::from_bytes(&bytes).unwrap();
        ctas.slice(..333);
        assert_eq!(ctas.randomizes.len(), 1);
        assert_eq!(ctas.randomizes[0].frame, 0);

        let mut ctas = Ctas::from_bytes(&bytes).unwrap();
        ctas.append(ctas.clone());
        assert_eq!(ctas.num_inputs(), 2045 * 2);
        assert_eq!(ctas.randomizes.len(), 4);
        assert_eq!(ctas.randomizes[0].frame, 0);
        assert_eq!(ctas.randomizes[1].frame, 811);
        assert_eq!(ctas.randomizes[2].frame, 2045);
        assert_eq!(ctas.randomizes[3].frame, 2045 + 811);
    }

    // TODO error tests
}
