use super::*;

fn difficulty(words: u64, percent: f64) -> Difficulty {
    Difficulty {
        words,
        // Rounded like a real count; the tests use shares that divide evenly.
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        new_words: (words as f64 * percent / 100.0).round() as u64,
        ..Difficulty::default()
    }
}

#[test]
fn bands_follow_the_share_of_new_words() {
    assert_eq!(difficulty(1000, 5.0).band(), DifficultyBand::Fits);
    assert_eq!(difficulty(1000, 5.1).band(), DifficultyBand::Stretch);
    assert_eq!(difficulty(1000, 12.0).band(), DifficultyBand::Stretch);
    assert_eq!(difficulty(1000, 12.1).band(), DifficultyBand::Hard);
    assert_eq!(Difficulty::default().band(), DifficultyBand::Unknown);
}

fn library_book(
    id: i64,
    title: &str,
    author: Option<&str>,
    language: &str,
    read: Option<i64>,
) -> LibraryBook {
    LibraryBook {
        id,
        title: title.into(),
        author: author.map(str::to_string),
        language_code: language.into(),
        last_read_at: read,
    }
}

#[test]
fn the_library_filters_searches_and_sorts_like_a_dictionary() {
    let books = [
        library_book(3, "Zadig", Some("Voltaire"), "fr", Some(30)),
        library_book(1, "Été", None, "fr", Some(10)),
        library_book(2, "Ensemble", Some("Émile Zola"), "fr", None),
        library_book(4, "Der Prozess", Some("Kafka"), "de", None),
    ];
    let arrange = |view: LibraryView| arrange_library(&books, &view);
    // Recent keeps the library's order.
    assert_eq!(arrange(LibraryView::default()), [3, 1, 2, 4]);
    // "é" sorts with "e": Ensemble, Été, then the rest.
    let by_title = LibraryView {
        sort: BookSort::Title,
        ..LibraryView::default()
    };
    assert_eq!(arrange(by_title), [4, 2, 1, 3]);
    let by_author = LibraryView {
        sort: BookSort::Author,
        ..LibraryView::default()
    };
    assert_eq!(arrange(by_author), [2, 4, 3, 1]);
    let added = LibraryView {
        sort: BookSort::Added,
        ..LibraryView::default()
    };
    assert_eq!(arrange(added), [4, 3, 2, 1]);
    // The search ignores case and accents, in titles and authors.
    let search = LibraryView {
        query: " emile ".into(),
        ..LibraryView::default()
    };
    assert_eq!(arrange(search), [2]);
    let reading_fr = LibraryView {
        language: Some("fr".into()),
        progress: BookProgress::Reading,
        ..LibraryView::default()
    };
    assert_eq!(arrange(reading_fr), [3, 1]);
    let not_started = LibraryView {
        progress: BookProgress::NotStarted,
        ..LibraryView::default()
    };
    assert_eq!(arrange(not_started), [2, 4]);
}

fn listed(
    id: i64,
    percent: f64,
    worth: u32,
    words: u64,
    popularity: u32,
    year: Option<i32>,
) -> ListedBook {
    ListedBook {
        id,
        title: format!("Book {id}"),
        popularity,
        year,
        difficulty: if words == 0 {
            Difficulty::default()
        } else {
            difficulty(words, percent)
        },
        worth_learning: worth,
    }
}

fn catalog() -> Vec<ListedBook> {
    vec![
        listed(4, 20.0, 500, 150_000, 0, None),
        listed(3, 9.0, 200, 50_000, 0, None),
        listed(1, 2.0, 3, 50_000, 0, None),
        listed(5, 15.0, 0, 12_000, 900, None),
        listed(2, 4.5, 40, 50_000, 0, None),
        listed(10, 0.0, 0, 0, 0, Some(1850)),
        listed(11, 0.0, 0, 0, 0, Some(1925)),
    ]
}

#[test]
fn best_fit_puts_fitting_books_first_those_teaching_most_ahead() {
    let books = catalog();
    // Fits (most to learn first), stretch, hard (easiest first), then not counted, newest first.
    assert_eq!(
        arrange_catalog(&books, &CatalogView::default(), None),
        [2, 1, 3, 5, 4, 11, 10]
    );
}

#[test]
fn filters_and_the_search_narrow_the_list() {
    let books = catalog();
    let fits = CatalogView {
        fit: Some(FitFilter::FitsMe),
        ..CatalogView::default()
    };
    assert_eq!(arrange_catalog(&books, &fits, None), [2, 1]);
    let stretch = CatalogView {
        fit: Some(FitFilter::Stretch),
        ..CatalogView::default()
    };
    assert_eq!(arrange_catalog(&books, &stretch, None), [3]);
    let short = CatalogView {
        length: Some(BookLength::Short),
        ..CatalogView::default()
    };
    assert_eq!(arrange_catalog(&books, &short, None), [5]);
    let long = CatalogView {
        length: Some(BookLength::Long),
        ..CatalogView::default()
    };
    assert_eq!(arrange_catalog(&books, &long, None), [4]);
    let found: HashSet<i64> = [1, 4, 10].into();
    assert_eq!(
        arrange_catalog(&books, &CatalogView::default(), Some(&found)),
        [1, 4, 10]
    );
    let shortest = CatalogView {
        sort: CatalogSort::Shortest,
        ..CatalogView::default()
    };
    assert_eq!(arrange_catalog(&books, &shortest, None)[..2], [5, 3]);
    assert_eq!(arrange_catalog(&books, &shortest, None)[5..], [10, 11]);
    let popular = CatalogView {
        sort: CatalogSort::Popular,
        ..CatalogView::default()
    };
    assert_eq!(arrange_catalog(&books, &popular, None)[0], 5);
}

#[test]
fn a_chapter_summary_counts_saved_raised_and_still_new() {
    let map = |pairs: &[(&str, Option<Status>)]| -> HashMap<String, Option<Status>> {
        pairs.iter().map(|(k, s)| ((*k).to_string(), *s)).collect()
    };
    let opened = map(&[
        ("perle", None),
        ("coq", None),
        ("lapidaire", Some(Status::Learning(1))),
        ("mil", None),
        ("grain", Some(Status::WellKnown)),
    ]);
    let now = map(&[
        ("perle", Some(Status::Learning(1))),
        // Marked known in bulk: not "saved".
        ("coq", Some(Status::WellKnown)),
        ("lapidaire", Some(Status::Learning(3))),
        ("mil", None),
        ("grain", Some(Status::WellKnown)),
    ]);
    assert_eq!(
        chapter_summary(&opened, &now),
        ChapterSummary {
            saved: 1,
            raised: 1,
            still_new: 1
        }
    );
}
