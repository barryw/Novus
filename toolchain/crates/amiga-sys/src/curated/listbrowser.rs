// Reviewed methods of the listbrowser.gadget handle. Each replaces the method
// ndkgen would generate for the vector of the same name; the raw vector stays.
// Reviewed against the NDK 3.2 listbrowser_gc.doc Autodocs.

// The list's `info` is the column count of its nodes, which all have the same.
crate::intuition::node_list!("listbrowser", "AllocListBrowserNodeA", FreeListBrowserNode, "LISTBROWSER_Labels", 0, |columns, count, node| (count == 0 || columns == node).then_some(node));

impl List<'_> {
    /// `LBNA_UserData` of the node at `position` in the list's present
    /// order, which its gadget changes when it sorts
    /// (`GetListBrowserNodeAttrsA`). `None` past the end.
    pub fn user_data(&self, position: usize) -> Option<t::ULONG> {
        let (node, mut data) = (self.node(position)?, 0u32);
        let mut tags = [t::TagItem { ti_Tag: t::LBNA_UserData, ti_Data: &raw mut data as u32 }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: the node is one of the list's, alive; the one tag points to a writable ULONG.
        unsafe { GetListBrowserNodeAttrsA(self.library.as_raw(), node.as_ptr(), tags.as_mut_ptr()) };
        Some(data)
    }

    /// How many columns the list's nodes have; zero for an empty list.
    pub fn columns(&self) -> usize { self.info as usize }
}

/// An attribute of a node, for [`Library::SetListBrowserNodeAttrsA`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(non_camel_case_types)]
pub enum NodeTag {
    /// `LBNA_UserData`: a number of the program's own, read back with [`List::user_data`].
    LBNA_UserData(t::ULONG),
    /// `LBNA_Selected`: the row is selected.
    LBNA_Selected(bool),
}

/// An attribute of a column, for `AllocLBColumnInfoA`
/// (listbrowser.gadget V45, on the handle's `v45()`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(non_camel_case_types)]
pub enum ColumnTag<'c> {
    /// `LBCIA_Title`: the column's title, of which the array gets a copy.
    LBCIA_Title(&'c core::ffi::CStr),
    /// `LBCIA_Weight`: the column's share of the width, 0 to 100 percent.
    /// A larger value is refused: the Autodoc gives no meaning to one.
    LBCIA_Weight(t::UWORD),
    /// `LBCIA_AutoSort`: the gadget sorts by this column when its title is
    /// clicked. Needs listbrowser.gadget V47, as the two below; refused before.
    LBCIA_AutoSort(bool),
    /// `LBCIA_Sortable`: the column can be sorted with `LBM_SORT`.
    LBCIA_Sortable(bool),
    /// `LBCIA_SortArrow`: the title shows which way the column is sorted.
    LBCIA_SortArrow(bool),
}

/// Column information from `AllocLBColumnInfoA`, freed when dropped
/// (`FreeLBColumnInfo`), or when the program ends if it is forgotten (see
/// [`crate::exit`]). It owns copies of the titles. A gadget that is given
/// it with `LISTBROWSER_ColumnInfo` owns it, and it is freed after the gadget.
pub struct ColumnInfo<'a> {
    library: core::marker::PhantomData<&'a Library>,
    info: core::ptr::NonNull<t::ColumnInfo>,
    columns: u16,
    /// True when every column was given a title.
    titled: bool,
    held: crate::exit::Tracked<HeldColumns>,
}

/// Column information to free and the copies of its titles, listed by
/// [`crate::exit`].
struct HeldColumns {
    library: Base,
    /// The array, or NULL once [`ColumnInfo::into_raw`] gave it up.
    info: *mut t::ColumnInfo,
    titles: *mut crate::intuition::Kept,
}

impl Drop for HeldColumns {
    fn drop(&mut self) {
        // SAFETY: AllocLBColumnInfoA returned the array and it is no
        // gadget's, or the gadget's object would own its guard, and that
        // object goes first; then the titles it pointed to are freed.
        unsafe {
            if !self.info.is_null() {
                FreeLBColumnInfo(self.library, self.info);
            }
            crate::intuition::Kept::free(self.titles);
        }
    }
}

impl<'a> ColumnInfo<'a> {
    /// Takes over column information obtained elsewhere. With no memory to
    /// list it, the array is freed and the result is `None`.
    ///
    /// # Safety
    /// `info` must be from the raw `AllocLBColumnInfoA` of this library, for
    /// `columns` columns of which each has a title if `titled`, be freed by
    /// nothing else, be no gadget's, and what it points to must stay valid for `'a`.
    pub unsafe fn from_raw(library: &'a Library, info: core::ptr::NonNull<t::ColumnInfo>, columns: u16, titled: bool) -> Option<Self> {
        let state = HeldColumns { library: library.as_raw(), info: info.as_ptr(), titles: core::ptr::null_mut() };
        // SAFETY: the value borrows `library`; an unlisted state frees the array when dropped.
        let held = unsafe { crate::exit::Tracked::with_parent(state, library.parent()) }.ok()?;
        Some(Self { library: core::marker::PhantomData, info, columns, titled, held })
    }

    /// The array, for raw vector calls. It belongs to the guard.
    pub fn as_raw(&self) -> core::ptr::NonNull<t::ColumnInfo> { self.info }

    /// Gives up the array without freeing it; free it with the raw
    /// `FreeLBColumnInfo`.
    ///
    /// # Safety
    /// Something must free the array: nothing does at exit. The copies of
    /// its titles are freed when the program ends or this library handle is
    /// dropped, whichever is first: the array must be freed before then.
    pub unsafe fn into_raw(self) -> core::ptr::NonNull<t::ColumnInfo> {
        let this = core::mem::ManuallyDrop::new(self);
        // SAFETY: `this` is never dropped, so its state is moved out once.
        let mut held = unsafe { core::ptr::read(&this.held) };
        if held.titles.is_null() {
            core::mem::forget(held.into_inner());
        } else {
            // The titles stay listed, as if their owner were forgotten: the
            // array still points to them, and nothing else could free them.
            held.info = core::ptr::null_mut();
            core::mem::forget(held);
        }
        this.info
    }

    /// How many columns the array describes.
    pub fn columns(&self) -> u16 { self.columns }

    /// True when every column has a title, which `LISTBROWSER_ColumnTitles` needs.
    pub(crate) fn titled(&self) -> bool { self.titled }
}

// Nothing to give back here: the listed state does that. The impl makes the
// compiler keep what this value borrows alive until it is dropped, so the
// library handle cannot be dropped first and free the state under it.
impl Drop for ColumnInfo<'_> {
    fn drop(&mut self) {}
}

/// What the methods of a level handle return for the library the handle
/// borrows. A level handle (`listbrowser.v45()?`) is a temporary; a guard
/// made through it borrows the library, not the temporary, so
/// `let info = listbrowser.v45()?.AllocLBColumnInfoA(..)?;` compiles.
pub trait Level {
    /// [`ColumnInfo`] borrowing the library.
    type ColumnInfo;
}

impl<'a> Level for V45<'a> {
    type ColumnInfo = ColumnInfo<'a>;
}

impl Library {
    /// The listbrowser.gadget class (`LISTBROWSER_GetClass`), for
    /// [`Intuition::NewObjectA`](crate::Intuition::NewObjectA). It borrows
    /// the handle: the library stays open while an object of the class lives.
    pub fn LISTBROWSER_GetClass(&self) -> Option<crate::intuition::Class<'_>> {
        // SAFETY: the handle holds the open base; the vector takes no arguments.
        crate::intuition::Class::of(unsafe { LISTBROWSER_GetClass(self.as_raw()) }, crate::intuition::ClassKind::ListBrowser, self.version())
    }

    /// Allocates a node for one row with a column for each string of `text`
    /// (`AllocListBrowserNodeA`, then `LBNA_Column` and `LBNCA_Text` for each
    /// column). The node gets a copy of the texts. Other attributes are set
    /// with [`Library::SetListBrowserNodeAttrsA`] or the raw vector.
    ///
    /// `None` without memory for the copy, when the vector returns NULL,
    /// and, without calling it, for no columns and for more than 32767. The
    /// Autodoc states neither a limit on the column count (its synopsis
    /// makes it a `UWORD`, the prototype a `ULONG`) nor that NULL means
    /// failure. Observed with listbrowser.gadget of AmigaOS 3.2: nodes of
    /// 255, 256, 1000 and 32767 columns are allocated, set, read back and
    /// freed correctly, at about 66 bytes a column; larger counts were not
    /// tried, hence the limit.
    ///
    /// ```no_run
    /// let listbrowser = amiga_sys::Listbrowser::open(0)?;
    /// let mut rows = listbrowser.NewList().ok_or("no list")?;
    /// let row = listbrowser.AllocListBrowserNodeA(&[c"Startup-Sequence", c"1024"]).ok_or("no node")?;
    /// rows.AddTail(row).map_err(|_| "a row with another number of columns")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocListBrowserNodeA(&self, text: &[&core::ffi::CStr]) -> Option<Node<'_>> {
        if text.is_empty() || text.len() > t::WORD::MAX as usize {
            return None;
        }
        // One block for all the texts, each followed by its NUL.
        let copy = core::ptr::NonNull::new(crate::intuition::Kept::new(0, text.iter().map(|text| text.to_bytes()), true))?;
        let mut none = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: the column count is 1 to 32767, the range exercised on
        // AmigaOS 3.2, and the tag list is empty.
        let Some(node) = core::ptr::NonNull::new(unsafe { AllocListBrowserNodeA(self.as_raw(), text.len() as u32, none.as_mut_ptr()) }) else {
            // SAFETY: no node was made to read the copy.
            unsafe { crate::intuition::Kept::free(copy.as_ptr()) };
            return None;
        };
        let node = Node { library: self, node, text: copy.as_ptr(), info: text.len() as u32 };
        let mut at = crate::intuition::Kept::bytes(copy.as_ptr());
        for (column, text) in text.iter().enumerate() {
            let mut tags = [
                t::TagItem { ti_Tag: t::LBNA_Column, ti_Data: column as u32 },
                t::TagItem { ti_Tag: t::LBNCA_Text, ti_Data: at as u32 },
                t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 },
            ];
            // SAFETY: the node is live and in no list, the column is one it
            // has, the tag list ends with TAG_DONE, and the string is a
            // NUL-terminated copy that lives as long as the node.
            unsafe { SetListBrowserNodeAttrsA(self.as_raw(), node.node.as_ptr(), tags.as_mut_ptr()) };
            // The copy of the next text follows this one's NUL.
            at = at.wrapping_add(text.to_bytes_with_nul().len());
        }
        Some(node)
    }

    /// Frees a node (`FreeListBrowserNode`), as dropping it does.
    pub fn FreeListBrowserNode(&self, node: Node<'_>) {
        drop(node);
    }

    /// Sets attributes of a node that is in no list yet
    /// (`SetListBrowserNodeAttrsA`): the guard is the proof that no gadget
    /// shows it. The raw vector takes every other attribute.
    pub fn SetListBrowserNodeAttrsA(&self, node: &mut Node<'_>, tags: &[NodeTag]) {
        for tag in tags {
            let (tag, data) = match *tag {
                NodeTag::LBNA_UserData(data) => (t::LBNA_UserData, data),
                NodeTag::LBNA_Selected(selected) => (t::LBNA_Selected, selected as u32),
            };
            let mut tags = [t::TagItem { ti_Tag: tag, ti_Data: data }, t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
            // SAFETY: the node is live and in no list; the list ends with
            // TAG_DONE and holds one number or boolean.
            unsafe { SetListBrowserNodeAttrsA(self.as_raw(), node.node.as_ptr(), tags.as_mut_ptr()) };
        }
    }
}

impl V45<'_> {
    /// Allocates column information for one column per entry of `columns`
    /// (`AllocLBColumnInfoA`, with `LBCIA_Column` before the tags of each
    /// column). The array gets copies of the titles.
    ///
    /// `None` when the vector returns NULL (the Autodoc's BUGS section says
    /// the function is not implemented, while the library publishes it from
    /// V45), without memory for the titles or to list the result, for no
    /// columns or more than 255, for a weight above 100, and before listbrowser.gadget V47 for
    /// the three sorting tags, which that version introduced.
    ///
    /// ```no_run
    /// use amiga_sys::listbrowser::ColumnTag;
    /// let listbrowser = amiga_sys::Listbrowser::open(45)?;
    /// let info = listbrowser.v45().ok_or("too old")?.AllocLBColumnInfoA(&[
    ///     &[ColumnTag::LBCIA_Title(c"Name"), ColumnTag::LBCIA_Weight(70)],
    ///     &[ColumnTag::LBCIA_Title(c"Size"), ColumnTag::LBCIA_Weight(30)],
    /// ]).ok_or("no column information")?;
    /// # Ok::<(), Box<dyn core::error::Error>>(())
    /// ```
    pub fn AllocLBColumnInfoA(&self, columns: &[&[ColumnTag<'_>]]) -> Option<<Self as Level>::ColumnInfo> {
        let library = self.0;
        // ponytail: 255 columns of 8 tags fit the stack array below; a longer list if anyone needs it
        const TAGS: usize = 8;
        if columns.is_empty() || columns.len() > 255 || columns.iter().any(|column| column.len() >= TAGS) {
            return None;
        }
        let old = library.version() < 47;
        let refused = |tag: &ColumnTag<'_>| match tag {
            ColumnTag::LBCIA_Weight(weight) => *weight > 100,
            ColumnTag::LBCIA_AutoSort(_) | ColumnTag::LBCIA_Sortable(_) | ColumnTag::LBCIA_SortArrow(_) => old,
            ColumnTag::LBCIA_Title(_) => false,
        };
        if columns.iter().any(|column| column.iter().any(refused)) {
            return None;
        }
        let mut none = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }];
        // SAFETY: the count is 1 to 255 and the tag list is empty.
        let info = core::ptr::NonNull::new(unsafe { AllocLBColumnInfoA(library.as_raw(), columns.len() as u32, none.as_mut_ptr()) })?;
        // SAFETY: the array is new, for this many columns, and no gadget's;
        // whether each column has a title is worked out below.
        let mut guard = unsafe { ColumnInfo::from_raw(library, info, columns.len() as u16, true) }?;
        for (number, column) in columns.iter().enumerate() {
            let mut tags = [t::TagItem { ti_Tag: t::TAG_DONE, ti_Data: 0 }; TAGS + 1];
            tags[0] = t::TagItem { ti_Tag: t::LBCIA_Column, ti_Data: number as u32 };
            let mut titled = false;
            for (item, tag) in tags[1..].iter_mut().zip(column.iter()) {
                *item = match *tag {
                    ColumnTag::LBCIA_Title(title) => {
                        // The guard frees the array if a title cannot be copied.
                        let copy = core::ptr::NonNull::new(crate::intuition::Kept::new(0, core::iter::once(title.to_bytes()), true))?;
                        // SAFETY: the block is new and joins the guard's chain.
                        unsafe { (*copy.as_ptr()).next = guard.held.titles };
                        guard.held.titles = copy.as_ptr();
                        titled = true;
                        t::TagItem { ti_Tag: t::LBCIA_Title, ti_Data: crate::intuition::Kept::bytes(copy.as_ptr()) as u32 }
                    }
                    ColumnTag::LBCIA_Weight(weight) => t::TagItem { ti_Tag: t::LBCIA_Weight, ti_Data: weight as u32 },
                    ColumnTag::LBCIA_AutoSort(on) => t::TagItem { ti_Tag: t::LBCIA_AutoSort, ti_Data: on as u32 },
                    ColumnTag::LBCIA_Sortable(on) => t::TagItem { ti_Tag: t::LBCIA_Sortable, ti_Data: on as u32 },
                    ColumnTag::LBCIA_SortArrow(on) => t::TagItem { ti_Tag: t::LBCIA_SortArrow, ti_Data: on as u32 },
                };
            }
            guard.titled &= titled;
            // SAFETY: the array is live and no gadget's; the list ends with
            // TAG_DONE, names a column the array has, and holds numbers,
            // booleans and titles the guard keeps until the array is freed.
            unsafe { SetLBColumnInfoAttrsA(library.as_raw(), info.as_ptr(), tags.as_mut_ptr()) };
        }
        Some(guard)
    }

    /// Frees column information (`FreeLBColumnInfo`), as dropping it does.
    pub fn FreeLBColumnInfo(&self, columninfo: ColumnInfo<'_>) {
        drop(columninfo);
    }
}
