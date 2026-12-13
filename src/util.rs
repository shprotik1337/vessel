/// Перемешивает срез алгоритмом Фишера — Йетса с PRNG SplitMix64 (сид из UUIDv4).
pub fn shuffle_slice<T>(slice: &mut [T]) {
    if slice.len() <= 1 {
        return;
    }
    let mut seed = [0u8; 16];
    let u = uuid::Uuid::new_v4();
    seed.copy_from_slice(u.as_bytes());
    let mut state = u128::from_le_bytes(seed);
    if state == 0 {
        state = 0x853c49e6748fea9b517cc1b727220a95;
    }
    for i in (1..slice.len()).rev() {
        state = state.wrapping_add(0x9e3779b97f4a7c15f39cc0605cedc835);
        let mut z = (state ^ (state >> 64)) as u64;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        let rand_val = z ^ (z >> 31);
        let j = (rand_val as usize) % (i + 1);
        slice.swap(i, j);
    }
}
