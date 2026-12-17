use core::marker::PhantomData;
use glam::{Mat2, Mat3, Vec2, Vec3};

/// A value as 32-bit words, read the same way on the CPU and on the GPU. A GPU buffer cannot hold a vector at the offsets
/// Rust lays one out at, so a formation travels as words, and the field reads its lists from them on both sides.
pub trait Words: Copy {
    const N: usize;
    fn read(w: &[u32], at: usize) -> Self;
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>);
}

impl Words for u32 {
    const N: usize = 1;
    fn read(w: &[u32], at: usize) -> Self {
        w[at]
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(*self);
    }
}

impl Words for i32 {
    const N: usize = 1;
    fn read(w: &[u32], at: usize) -> Self {
        w[at] as i32
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(*self as u32);
    }
}

impl Words for usize {
    const N: usize = 1;
    fn read(w: &[u32], at: usize) -> Self {
        w[at] as usize
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(u32::try_from(*self).expect("a count fits a word"));
    }
}

impl Words for bool {
    const N: usize = 1;
    fn read(w: &[u32], at: usize) -> Self {
        w[at] != 0
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(*self as u32);
    }
}

impl Words for f32 {
    const N: usize = 1;
    fn read(w: &[u32], at: usize) -> Self {
        f32::from_bits(w[at])
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.to_bits());
    }
}

impl Words for Vec2 {
    const N: usize = 2;
    fn read(w: &[u32], at: usize) -> Self {
        Vec2::new(f32::read(w, at), f32::read(w, at + 1))
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        self.x.write(out);
        self.y.write(out);
    }
}

impl Words for Vec3 {
    const N: usize = 3;
    fn read(w: &[u32], at: usize) -> Self {
        Vec3::new(f32::read(w, at), f32::read(w, at + 1), f32::read(w, at + 2))
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        self.x.write(out);
        self.y.write(out);
        self.z.write(out);
    }
}

impl Words for Mat2 {
    const N: usize = 4;
    fn read(w: &[u32], at: usize) -> Self {
        Mat2::from_cols(Vec2::read(w, at), Vec2::read(w, at + 2))
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        self.x_axis.write(out);
        self.y_axis.write(out);
    }
}

impl Words for Mat3 {
    const N: usize = 9;
    fn read(w: &[u32], at: usize) -> Self {
        Mat3::from_cols(Vec3::read(w, at), Vec3::read(w, at + 3), Vec3::read(w, at + 6))
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        self.x_axis.write(out);
        self.y_axis.write(out);
        self.z_axis.write(out);
    }
}

impl<T: Words, const K: usize> Words for [T; K] {
    const N: usize = T::N * K;
    fn read(w: &[u32], at: usize) -> Self {
        let mut out = [T::read(w, at); K];
        let mut i = 1;
        while i < K {
            out[i] = T::read(w, at + i * T::N);
            i += 1;
        }
        out
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        for v in self {
            v.write(out);
        }
    }
}

/// A value or none, as the GPU can hold one: an `Option` whose payload is a large struct does not compile there.
#[derive(Clone, Copy)]
pub struct Maybe<T> {
    pub some: bool,
    pub value: T,
}

#[cfg(not(target_arch = "spirv"))]
impl<T: Words> Maybe<T> {
    pub fn of(v: Option<T>) -> Self {
        match v {
            Some(value) => Maybe { some: true, value },
            None => Maybe { some: false, value: T::read(&vec![0; T::N], 0) },
        }
    }

    pub fn get(&self) -> Option<&T> {
        self.some.then_some(&self.value)
    }
}

impl<T: Words> Words for Maybe<T> {
    const N: usize = 1 + T::N;
    fn read(w: &[u32], at: usize) -> Self {
        Maybe { some: w[at] != 0, value: T::read(w, at + 1) }
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.some as u32);
        self.value.write(out);
    }
}

/// A run of values in the words, by where it starts and how many it holds.
pub struct List<T> {
    at: u32,
    len: u32,
    of: PhantomData<T>,
}

impl<T> Clone for List<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for List<T> {}

impl<T: Words> List<T> {
    pub fn len(self) -> usize {
        self.len as usize
    }

    pub fn get(self, w: &[u32], i: usize) -> T {
        T::read(w, self.at as usize + i * T::N)
    }

    #[cfg(not(target_arch = "spirv"))]
    pub fn iter<'a>(&'a self, w: &'a [u32]) -> impl Iterator<Item = T> + 'a {
        (0..self.len()).map(move |i| self.get(w, i))
    }
}

impl<T: Words> Words for List<T> {
    const N: usize = 2;
    fn read(w: &[u32], at: usize) -> Self {
        List { at: w[at], len: w[at + 1], of: PhantomData }
    }
    #[cfg(not(target_arch = "spirv"))]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.at);
        out.push(self.len);
    }
}

/// The words a formation's lists are laid out in, and its roots.
#[cfg(not(target_arch = "spirv"))]
#[derive(Default)]
pub struct Heap(pub Vec<u32>);

#[cfg(not(target_arch = "spirv"))]
impl Heap {
    pub fn list<T: Words>(&mut self, items: &[T]) -> List<T> {
        let at = u32::try_from(self.0.len()).expect("the heap fits 32-bit offsets");
        for v in items {
            v.write(&mut self.0);
        }
        List { at, len: u32::try_from(items.len()).expect("a list fits a word"), of: PhantomData }
    }

    /// Overwrites the `i`th value of `list`.
    pub fn set<T: Words>(&mut self, list: List<T>, i: usize, v: T) {
        let mut words = Vec::with_capacity(T::N);
        v.write(&mut words);
        let at = list.at as usize + i * T::N;
        self.0[at..at + T::N].copy_from_slice(&words);
    }

    /// Appends `v` and returns where it starts.
    pub fn put<T: Words>(&mut self, v: &T) -> u32 {
        let at = self.0.len() as u32;
        v.write(&mut self.0);
        at
    }
}

/// Declares a struct and lays it out as words, field after field.
macro_rules! words {
    ($(#[$m:meta])* $v:vis struct $name:ident { $($(#[$fm:meta])* $fv:vis $f:ident : $t:ty),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy)]
        $v struct $name { $($(#[$fm])* $fv $f: $t),* }

        impl $crate::words::Words for $name {
            const N: usize = 0 $(+ <$t as $crate::words::Words>::N)*;
            #[allow(unused_assignments)]
            fn read(w: &[u32], at: usize) -> Self {
                let mut at = at;
                $(
                    let $f = <$t as $crate::words::Words>::read(w, at);
                    at += <$t as $crate::words::Words>::N;
                )*
                $name { $($f),* }
            }
            #[cfg(not(target_arch = "spirv"))]
            fn write(&self, out: &mut Vec<u32>) {
                $($crate::words::Words::write(&self.$f, out);)*
            }
        }
    };
}
pub(crate) use words;
