//! What a book states of itself besides its title: which edition it is, and who made it in which
//! role. A store page, a catalogue record, and a saved book must read the same words the same way,
//! so the rules live apart from the Vault, small enough for the extension to load beside a page.

mod edition;
mod forms;
mod page;
mod people;
mod text;

pub use edition::{
    Wording, distinct_editions, edition_label, edition_number, edition_parts, names_revision,
    same_label, special_edition, title_parts, with_extra, wording,
};
pub use forms::current_form;
pub use page::{PageCredit, page_authors};
pub use people::{
    Person, entry, is_lifetime, name_key, people, record_people, stored_people, supporting, writing,
};
pub use text::{comparable, is_hyphen, is_space, tidy};
