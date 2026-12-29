use rusqlite::{
    ToSql,
    types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef},
};

/// The id of a row of `board_moves`. A later move has a larger one.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct MoveId(pub(crate) i64);

/// The id of a row of `board_ticks`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TickId(pub(crate) i64);

/// Where a moved card was put.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KeptPlace {
    Todo,
    Doing,
    Waiting,
    Done,
    Bin,
}

impl KeptPlace {
    fn as_sql(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Waiting => "waiting",
            Self::Done => "done",
            Self::Bin => "bin",
        }
    }
}

impl ToSql for KeptPlace {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_sql().into())
    }
}

impl FromSql for KeptPlace {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "todo" => Ok(Self::Todo),
            "doing" => Ok(Self::Doing),
            "waiting" => Ok(Self::Waiting),
            "done" => Ok(Self::Done),
            "bin" => Ok(Self::Bin),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

/// A card Darren moved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct KeptMove {
    pub(crate) id: MoveId,
    pub(crate) card: String,
    pub(crate) to: KeptPlace,
    /// What the card's file said when it was moved, as the board words it. The
    /// move holds only while the file still says this.
    pub(crate) file_said: String,
}

/// A check Darren ticked or unticked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct KeptTick {
    pub(crate) id: TickId,
    pub(crate) card: String,
    /// The check's whole text, by which it is found in the file again.
    pub(crate) check_text: String,
    pub(crate) met: bool,
}

/// Everything that is kept, read in one transaction.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct KeptChanges {
    pub(crate) moves: Vec<KeptMove>,
    pub(crate) ticks: Vec<KeptTick>,
}

/// Rows the ticket files have overtaken.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct FinishedRows {
    pub(crate) moves: Vec<MoveId>,
    pub(crate) ticks: Vec<TickId>,
}

impl FinishedRows {
    pub(crate) fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.ticks.is_empty()
    }
}

/// One thing to keep or to stop keeping.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum BoardEdit {
    /// Replaces the card's move, if it has one.
    KeepMove {
        card: String,
        to: KeptPlace,
        file_said: String,
    },
    DropMove {
        card: String,
    },
    /// Replaces the tick of this check, if it has one.
    KeepTick {
        card: String,
        check_text: String,
        met: bool,
    },
    DropTick {
        card: String,
        check_text: String,
    },
}
