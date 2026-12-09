const MAX_CAPACITY: usize = u16::MAX as usize + 1;
const VACANT: u32 = u32::MAX;
const RETIRED: u32 = u32::MAX - 1;

/// A handle to one live row of a slot table.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct EntityId {
    pub index: u16,
    pub generation: u16,
}

impl EntityId {
    pub const fn index(self) -> usize {
        self.index as usize
    }
}

/// Fixed-capacity indices for payloads stored in separate SoA columns.
///
/// Inserts append to the dense list. Removing an entry swaps in the last
/// live index. Freed indices are reused most-recently-freed first.
#[derive(Clone)]
pub struct Slots<const CAPACITY: usize> {
    generations: Box<[u16]>,
    dense_positions: Box<[u32]>,
    dense: Box<[u16]>,
    free: Box<[u16]>,
    live_len: usize,
    free_len: usize,
    next_unused: usize,
}

impl<const CAPACITY: usize> Slots<CAPACITY> {
    /// Allocates all index storage for an empty table.
    ///
    /// Panics if `CAPACITY` exceeds the `u16` index space.
    pub fn new() -> Self {
        assert!(
            CAPACITY <= MAX_CAPACITY,
            "Slots capacity exceeds the u16 index space"
        );
        Self {
            generations: vec![0; CAPACITY].into_boxed_slice(),
            dense_positions: vec![VACANT; CAPACITY].into_boxed_slice(),
            dense: vec![0; CAPACITY].into_boxed_slice(),
            free: vec![0; CAPACITY].into_boxed_slice(),
            live_len: 0,
            free_len: 0,
            next_unused: 0,
        }
    }

    /// Returns `None` when every slot is live or retired.
    pub fn insert(&mut self) -> Option<EntityId> {
        let index = if self.free_len > 0 {
            self.free_len -= 1;
            self.free[self.free_len]
        } else if self.next_unused < CAPACITY {
            let index = self.next_unused as u16;
            self.next_unused += 1;
            index
        } else {
            return None;
        };

        let row = usize::from(index);
        self.dense[self.live_len] = index;
        self.dense_positions[row] = self.live_len as u32;
        self.live_len += 1;
        Some(EntityId {
            index,
            generation: self.generations[row],
        })
    }

    /// Invalidates a live handle. Slots at the terminal generation retire permanently.
    pub fn remove(&mut self, id: EntityId) -> bool {
        if !self.contains(id) {
            return false;
        }

        let row = id.index();
        let position = self.dense_positions[row];
        self.live_len -= 1;
        let moved = self.dense[self.live_len];
        self.dense[position as usize] = moved;
        self.dense_positions[usize::from(moved)] = position;

        if id.generation == u16::MAX {
            self.dense_positions[row] = RETIRED;
        } else {
            self.dense_positions[row] = VACANT;
            self.generations[row] += 1;
            self.free[self.free_len] = id.index;
            self.free_len += 1;
        }
        true
    }

    pub fn contains(&self, id: EntityId) -> bool {
        self.id_at(id.index()) == Some(id)
    }

    pub fn id_at(&self, index: usize) -> Option<EntityId> {
        let position = *self.dense_positions.get(index)?;
        (position < self.live_len as u32).then(|| EntityId {
            index: index as u16,
            generation: self.generations[index],
        })
    }

    pub fn indices(&self) -> &[u16] {
        &self.dense[..self.live_len]
    }

    pub const fn len(&self) -> usize {
        self.live_len
    }

    pub const fn is_empty(&self) -> bool {
        self.live_len == 0
    }

    /// Emits length-prefixed `(index, generation)` pairs in dense, reuse, and
    /// retired index order. Their counts imply the first never-used index.
    /// The encoding excludes unused storage and the static capacity.
    pub(crate) fn write_state(&self, mut write: impl FnMut(u16)) {
        write_len(self.live_len, &mut write);
        for &index in self.indices() {
            write(index);
            write(self.generations[usize::from(index)]);
        }

        write_len(self.free_len, &mut write);
        for &index in self.free[..self.free_len].iter().rev() {
            write(index);
            write(self.generations[usize::from(index)]);
        }

        let retired_len = self.next_unused - self.live_len - self.free_len;
        write_len(retired_len, &mut write);
        if retired_len != 0 {
            for (index, &position) in self.dense_positions[..self.next_unused].iter().enumerate() {
                if position == RETIRED {
                    write(index as u16);
                    write(self.generations[index]);
                }
            }
        }
    }
}

impl<const CAPACITY: usize> Default for Slots<CAPACITY> {
    fn default() -> Self {
        Self::new()
    }
}

fn write_len(len: usize, write: &mut impl FnMut(u16)) {
    write(len as u16);
    write((len >> u16::BITS) as u16);
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};

    fn state<const CAPACITY: usize>(slots: &Slots<CAPACITY>) -> Vec<u16> {
        let mut words = Vec::new();
        slots.write_state(|word| words.push(word));
        words
    }

    #[test]
    fn handle_uses_exactly_two_u16_words() {
        assert_eq!(size_of::<EntityId>(), 4);
        assert_eq!(align_of::<EntityId>(), align_of::<u16>());
        assert_eq!(offset_of!(EntityId, index), 0);
        assert_eq!(offset_of!(EntityId, generation), 2);
    }

    #[test]
    fn zero_capacity_is_empty_and_accepts_no_handles() {
        let mut slots = Slots::<0>::default();
        let id = EntityId {
            index: 0,
            generation: 0,
        };
        assert!(slots.is_empty());
        assert_eq!(slots.len(), 0);
        assert_eq!(slots.indices(), &[]);
        assert_eq!(slots.insert(), None);
        assert_eq!(slots.id_at(0), None);
        assert_eq!(slots.id_at(usize::MAX), None);
        assert!(!slots.contains(id));
        assert!(!slots.remove(id));
        assert_eq!(state(&slots), [0; 6]);
    }

    #[test]
    fn full_u16_index_space_is_addressable() {
        let mut slots = Slots::<MAX_CAPACITY>::new();
        for expected in 0..MAX_CAPACITY {
            assert_eq!(slots.insert().unwrap().index(), expected);
        }
        let last = slots.id_at(MAX_CAPACITY - 1).unwrap();
        assert_eq!(last.index, u16::MAX);
        assert_eq!(slots.len(), MAX_CAPACITY);
        assert_eq!(slots.insert(), None);
        assert_eq!(slots.id_at(MAX_CAPACITY), None);
        assert_eq!(slots.id_at(usize::MAX), None);
        assert_eq!(&state(&slots)[..2], &[0, 1]);
        assert!(slots.remove(last));
        assert_eq!(slots.insert().unwrap().index, u16::MAX);
        assert!(!slots.contains(last));
    }

    #[test]
    #[should_panic(expected = "Slots capacity exceeds the u16 index space")]
    fn rejects_capacity_beyond_the_maximum_handle_index() {
        Slots::<{ MAX_CAPACITY + 1 }>::new();
    }

    #[test]
    fn saturation_is_nonmutating_and_a_vacancy_is_reused() {
        let mut slots = Slots::<3>::new();
        let handles: [EntityId; 3] = core::array::from_fn(|_| slots.insert().unwrap());
        let full = state(&slots);
        assert_eq!(slots.insert(), None);
        assert_eq!(state(&slots), full);
        assert!(slots.remove(handles[1]));
        let replacement = slots.insert().unwrap();
        assert_eq!(replacement.index, handles[1].index);
        assert_eq!(replacement.generation, handles[1].generation + 1);
        assert!(slots.contains(replacement));
        assert_eq!(slots.insert(), None);
    }

    #[test]
    fn removal_swaps_the_last_index_and_keeps_other_handles_live() {
        let mut slots = Slots::<6>::new();
        let handles: [EntityId; 5] = core::array::from_fn(|_| slots.insert().unwrap());
        assert!(slots.remove(handles[1]));
        assert_eq!(slots.indices(), &[0, 4, 2, 3]);
        assert_eq!(slots.id_at(4), Some(handles[4]));
        assert!(slots.remove(handles[4]));
        assert_eq!(slots.indices(), &[0, 3, 2]);
        assert!(slots.remove(handles[2]));
        assert_eq!(slots.indices(), &[0, 3]);
        assert!(slots.remove(handles[0]));
        assert_eq!(slots.indices(), &[3]);
        assert!(slots.remove(handles[3]));
        assert!(slots.is_empty());
        assert!(slots.indices().is_empty());
    }

    #[test]
    fn stale_and_out_of_range_handles_cannot_mutate_live_rows() {
        let mut slots = Slots::<2>::new();
        let stale = slots.insert().unwrap();
        assert!(slots.remove(stale));
        assert_eq!(slots.id_at(stale.index()), None);
        let current = slots.insert().unwrap();
        let snapshot = state(&slots);
        for rejected in [
            stale,
            EntityId {
                index: 1,
                ..current
            },
            EntityId {
                index: u16::MAX,
                ..current
            },
        ] {
            assert!(!slots.contains(rejected));
            assert!(!slots.remove(rejected));
        }
        assert_eq!(state(&slots), snapshot);
        assert_eq!(slots.id_at(current.index()), Some(current));
    }

    #[test]
    fn terminal_generation_retires_without_wrapping() {
        let mut slots = Slots::<2>::new();
        let initial = slots.insert().unwrap();
        let mut current = initial;
        for generation in 1..u16::MAX {
            assert!(slots.remove(current));
            current = slots.insert().unwrap();
            assert_eq!(current.index, initial.index);
            assert_eq!(current.generation, generation);
            assert!(!slots.contains(initial));
        }
        assert!(slots.remove(current));
        assert_eq!(state(&slots), [0, 0, 1, 0, 0, u16::MAX, 0, 0]);
        let terminal = slots.insert().unwrap();
        assert_eq!(terminal.generation, u16::MAX);
        assert!(slots.remove(terminal));
        assert!(!slots.remove(terminal));
        assert!(!slots.contains(initial));
        assert_eq!(slots.id_at(terminal.index()), None);
        assert_eq!(state(&slots), [0, 0, 0, 0, 1, 0, 0, u16::MAX]);
        assert_eq!(slots.insert().unwrap().index, 1);
        assert_eq!(slots.insert(), None);
    }

    #[test]
    fn state_records_dense_order_even_with_the_same_live_handles() {
        let mut left = Slots::<4>::new();
        let mut right = Slots::<4>::new();
        for _ in 0..4 {
            assert_eq!(left.insert(), right.insert());
        }
        for (slots, order) in [(&mut left, [0, 1]), (&mut right, [1, 0])] {
            for index in order {
                assert!(slots.remove(slots.id_at(index).unwrap()));
                assert_eq!(slots.insert().unwrap().index(), index);
            }
        }
        for index in 0..4 {
            assert_eq!(left.id_at(index), right.id_at(index));
        }
        assert_ne!(left.indices(), right.indices());
        assert_ne!(state(&left), state(&right));
    }

    #[test]
    fn state_records_free_indices_in_next_allocation_order() {
        let mut left = Slots::<4>::new();
        let mut right = Slots::<4>::new();
        for _ in 0..3 {
            assert_eq!(left.insert(), right.insert());
        }
        for (slots, order) in [(&mut left, [2, 1]), (&mut right, [1, 2])] {
            for index in order {
                assert!(slots.remove(slots.id_at(index).unwrap()));
            }
        }
        assert_eq!(left.indices(), right.indices());
        assert_eq!(state(&left), [1, 0, 0, 0, 2, 0, 1, 1, 2, 1, 0, 0]);
        assert_eq!(state(&right), [1, 0, 0, 0, 2, 0, 2, 1, 1, 1, 0, 0]);
        assert_eq!(left.insert().unwrap().index, 1);
        assert_eq!(right.insert().unwrap().index, 2);
    }

    #[test]
    fn state_records_generations_for_free_and_live_indices() {
        let mut left = Slots::<1>::new();
        let mut right = Slots::<1>::new();
        let initial = left.insert().unwrap();
        assert_eq!(right.insert(), Some(initial));
        assert!(left.remove(initial));
        assert!(right.remove(initial));
        let replacement = right.insert().unwrap();
        assert!(right.remove(replacement));
        assert_eq!(left.indices(), right.indices());
        assert_ne!(state(&left), state(&right));
        assert_ne!(left.insert(), right.insert());
        assert_eq!(left.indices(), right.indices());
        assert_ne!(state(&left), state(&right));
    }

    #[test]
    fn state_ignores_capacity_and_never_used_storage() {
        let mut small = Slots::<3>::new();
        let mut large = Slots::<128>::new();
        assert_eq!(state(&small), state(&large));
        for _ in 0..3 {
            assert_eq!(small.insert(), large.insert());
        }
        let middle = small.id_at(1).unwrap();
        assert!(small.remove(middle));
        assert!(large.remove(middle));
        assert_eq!(state(&small), state(&large));
        assert_eq!(small.insert(), large.insert());
        assert_eq!(state(&small), state(&large));
    }

    #[test]
    fn churn_preserves_dense_and_generation_invariants() {
        const CAPACITY: usize = 31;
        let mut slots = Slots::<CAPACITY>::new();
        let mut replica = Slots::<CAPACITY>::new();
        let mut live = [None; CAPACITY];
        let mut generations = [0; CAPACITY];
        let mut random = 0x483a_e541_u32;

        for step in 0..8_192 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let index = (random >> 12) as usize % CAPACITY;
            if random & 1 == 0 {
                let next = slots.insert();
                assert_eq!(replica.insert(), next);
                if let Some(id) = next {
                    assert_eq!(live[id.index()], None);
                    assert_eq!(id.generation, generations[id.index()]);
                    live[id.index()] = Some(id);
                } else {
                    assert!(live.iter().all(Option::is_some));
                }
            } else {
                let candidate = EntityId {
                    index: index as u16,
                    generation: generations[index],
                };
                let removed = live[index].take().is_some();
                assert_eq!(slots.remove(candidate), removed);
                assert_eq!(replica.remove(candidate), removed);
                if removed {
                    generations[index] += 1;
                }
                assert!(!slots.contains(candidate));
            }

            let mut seen = [false; CAPACITY];
            for &dense in slots.indices() {
                let row = usize::from(dense);
                assert!(!seen[row]);
                assert!(live[row].is_some());
                seen[row] = true;
            }
            for (row, &expected) in live.iter().enumerate() {
                assert_eq!(seen[row], expected.is_some());
                assert_eq!(slots.id_at(row), expected);
            }
            assert_eq!(slots.indices(), replica.indices());
            if step % 127 == 0 {
                assert_eq!(state(&slots), state(&replica));
            }
        }
    }
}
