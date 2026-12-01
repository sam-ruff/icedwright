//! Work spread over the machine's cores.

/// `work` applied to each of `items`, in order, on as many threads as the machine has cores.
/// The first error is returned; a worker that panics is reported as `panicked()`.
pub fn map<T: Sync, U: Send, E: Send>(
    items: &[T],
    work: impl Fn(&T) -> Result<U, E> + Sync,
    panicked: impl Fn() -> E,
) -> Result<Vec<U>, E> {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let chunk = items.len().div_ceil(threads).max(1);
    let run = |part: &[T]| part.iter().map(&work).collect::<Result<Vec<U>, E>>();
    if items.len() <= chunk {
        return run(items);
    }
    std::thread::scope(|scope| {
        let workers: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(move || run(part)))
            .collect();
        let mut out = Vec::with_capacity(items.len());
        for worker in workers {
            out.extend(worker.join().map_err(|_| panicked())??);
        }
        Ok(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_keep_the_order_of_their_items() -> Result<(), String> {
        let items: Vec<u32> = (0..1000).collect();
        let doubled = map(&items, |n| Ok::<_, String>(n * 2), || "panicked".to_owned())?;
        assert_eq!(doubled, items.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert!(map(&[] as &[u32], |n| Ok::<_, String>(*n), String::new)?.is_empty());
        Ok(())
    }

    #[test]
    fn an_error_from_any_item_is_returned() {
        let items: Vec<u32> = (0..1000).collect();
        let found = map(
            &items,
            |n| {
                if *n == 777 {
                    Err(format!("bad {n}"))
                } else {
                    Ok(*n)
                }
            },
            || "panicked".to_owned(),
        );
        assert_eq!(found, Err("bad 777".to_owned()));
    }
}
