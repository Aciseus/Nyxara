//! What is different between two texts, line by line.

/// A line as it is in both, or in the old or the new one only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line<'a> {
    Same(&'a str),
    Old(&'a str),
    New(&'a str),
    /// So many lines that are the same are left out here.
    Left(usize),
}

/// More changes than this are not looked for one by one: then all lines between the first and the last change count as changed.
const MOST: usize = 1500;

/// The shortest way from the old lines to the new ones (Myers, "An O(ND) Difference Algorithm and Its Variations").
fn steps<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<Line<'a>> {
    let (n, m) = (old.len() as isize, new.len() as isize);
    let most = (n + m).min(MOST as isize);
    let at = |k: isize| (k + most + 1) as usize;
    let mut far = vec![0isize; 2 * most as usize + 3];
    let mut before = Vec::new();
    let mut found = false;
    'all: for d in 0..=most {
        before.push(far[at(-d)..=at(d)].to_vec());
        for k in (-d..=d).step_by(2) {
            let down = k == -d || k != d && far[at(k - 1)] < far[at(k + 1)];
            let mut x = if down { far[at(k + 1)] } else { far[at(k - 1)] + 1 };
            while x < n && x - k < m && x - k >= 0 && old[x as usize] == new[(x - k) as usize] { x += 1; }
            far[at(k)] = x;
            if x >= n && x - k >= m {
                found = true;
                break 'all;
            }
        }
    }
    if !found {
        return old.iter().map(|line| Line::Old(line)).chain(new.iter().map(|line| Line::New(line))).collect();
    }
    // back from the end, one change at a time
    let (mut x, mut y, mut way) = (n, m, Vec::new());
    for d in (0..before.len() as isize).rev() {
        let kept = &before[d as usize];
        let reach = |k: isize| if k.abs() <= d { kept[(k + d) as usize] } else { 0 };
        let k = x - y;
        let down = k == -d || k != d && reach(k - 1) < reach(k + 1);
        let from = if down { k + 1 } else { k - 1 };
        let (start_x, start_y) = if d == 0 { (0, 0) } else { (reach(from), reach(from) - from) };
        while x > start_x && y > start_y {
            (x, y) = (x - 1, y - 1);
            way.push(Line::Same(old[x as usize]));
        }
        if d > 0 {
            way.push(if down { Line::New(new[start_y as usize]) } else { Line::Old(old[start_x as usize]) });
            (x, y) = (start_x, start_y);
        }
    }
    way.reverse();
    way
}

/// The changed lines with `around` lines before and after each, and how many lines were taken out and added.
pub fn lines<'a>(old: &'a str, new: &'a str, around: usize) -> (Vec<Line<'a>>, usize, usize) {
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let mut all: Vec<Line> = old[..head].iter().map(|line| Line::Same(line)).collect();
    all.extend(steps(&old[head..old.len() - tail], &new[head..new.len() - tail]));
    all.extend(old[old.len() - tail..].iter().map(|line| Line::Same(line)));
    let count = |which: fn(&Line) -> bool| all.iter().filter(|line| which(line)).count();
    let (gone, added) = (count(|line| matches!(line, Line::Old(_))), count(|line| matches!(line, Line::New(_))));
    let mut near = vec![false; all.len()];
    for (at, _) in all.iter().enumerate().filter(|(_, line)| !matches!(line, Line::Same(_))) {
        near[at.saturating_sub(around)..(at + around + 1).min(all.len())].fill(true);
    }
    let mut shown = Vec::new();
    for (line, near) in all.into_iter().zip(near) {
        match shown.last_mut() {
            _ if near => shown.push(line),
            Some(Line::Left(count)) => *count += 1,
            _ => shown.push(Line::Left(1)),
        }
    }
    (shown, gone, added)
}

#[cfg(test)]
mod tests {
    use nyxara_manager::compare::*;

    /// Both texts come out of the difference again.
    fn check(old: &str, new: &str) -> (usize, usize) {
        let (all, gone, added) = lines(old, new, usize::MAX >> 1);
        if (gone, added) == (0, 0) {
            assert_eq!((old, all.len()), (new, usize::from(!old.is_empty())));
            return (0, 0);
        }
        let side = |which: fn(&Line) -> bool| all.iter().filter(|line| which(line)).map(|line| match line { Line::Same(text) | Line::Old(text) | Line::New(text) => *text, Line::Left(_) => panic!() }).collect::<Vec<_>>();
        assert_eq!(side(|line| !matches!(line, Line::New(_))), old.lines().collect::<Vec<_>>());
        assert_eq!(side(|line| !matches!(line, Line::Old(_))), new.lines().collect::<Vec<_>>());
        (gone, added)
    }

    #[test]
    fn the_shortest_way_is_found() {
        assert_eq!(check("a\nb\nc\nd", "a\nx\nc\nd\ne"), (1, 2));
        assert_eq!(check("a\nb\nc\na\nb\nb\na", "c\nb\na\nb\na\nc"), (3, 2));           // the example of the paper: five steps
        for (old, new, expected) in [("", "", (0, 0)), ("", "a", (0, 1)), ("a", "", (1, 0)), ("a\nb", "a\nb", (0, 0)), ("a\nb", "c\nd", (2, 2)), ("a\na\na", "a", (2, 0))] {
            assert_eq!(check(old, new), expected, "{old:?} {new:?}");
        }
    }

    /// All pairs of short texts: nothing is lost, and no way is longer than the one by common lines.
    #[test]
    fn every_short_text() {
        let texts: Vec<String> = (0..81u32).map(|number| (0..4).map(|at| ["a", "b", "c"][(number / 3u32.pow(at) % 3) as usize]).collect::<Vec<_>>().join("\n")).collect();
        for old in &texts {
            for new in &texts {
                let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
                let mut common = [[0usize; 5]; 5];
                for x in 0..4 { for y in 0..4 { common[x + 1][y + 1] = if a[x] == b[y] { common[x][y] + 1 } else { common[x][y + 1].max(common[x + 1][y]) }; } }
                assert_eq!(check(old, new), (4 - common[4][4], 4 - common[4][4]), "{old:?} {new:?}");
            }
        }
    }

    #[test]
    fn far_lines_are_left_out() {
        let old: String = (0..100).map(|number| format!("{number}\n")).collect();
        let new = old.replace("50\n", "fifty\n");
        let (shown, gone, added) = lines(&old, &new, 2);
        assert_eq!((gone, added), (1, 1));
        assert_eq!(shown, [Line::Left(48), Line::Same("48"), Line::Same("49"), Line::Old("50"), Line::New("fifty"), Line::Same("51"), Line::Same("52"), Line::Left(47)]);
        // two texts that have nothing in common are not compared for ever
        let other: String = (0..5000).map(|number| format!("x{number}\n")).collect();
        assert_eq!(lines(&old, &other, 0).1, 100);
        let long: String = (0..5000).map(|number| format!("y{number}\n")).collect();
        assert_eq!((lines(&long, &other, 0).1, lines(&long, &other, 0).2), (5000, 5000));
    }
}
