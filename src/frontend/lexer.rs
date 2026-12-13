use std::str::FromStr;

pub struct Lexer<'src> {
    src: &'src str,
    position: usize,
}

/// A single token produced by the lexer
pub type Token<'src> = Spanned<TokenKind<'src>>;
pub type LexError<'src> = Spanned<LexErrorKind<'src>>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TokenKind<'src> {
    Ident(&'src str),
    Integer(i64),
    Keyword(Keyword),
    Punct(Punct),
    Eof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spanned<K> {
    pub kind: K,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// A byte range `[start, end)` in the source used to
/// indicate errors on the respective file
pub struct Span {
    start: u32,
    end: u32,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum LexErrorKind<'src> {
    #[error("unexpected character '{0}'")]
    UnexpectedChar(char),
    #[error("integer '{0}' doesn't fit in 64 bits")]
    InvalidInteger(&'src str),
    #[error("'{0}' is not a valid number")]
    InvalidNumber(&'src str),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Punct {
    Plus,       // +
    Minus,      // -
    Star,       // *
    Slash,      // /
    Percent,    // %
    Eq,         // =
    Gt,         // >
    Lt,         // <
    EqEq,       // ==
    BangEq,     // !=
    LtEq,       // <=
    GtEq,       // >=
    PlusEq,     // +=
    MinusEq,    // -=
    StarEq,     // *=
    SlashEq,    // /=
    PlusPlus,   // ++
    MinusMinus, // --
    AndAnd,     // &&
    OrOr,       // ||
    Bang,       // !
    Semicolon,  // ;
    Comma,      // ,
    OpenParen,  // (
    CloseParen, // )
    OpenBrace,  // {
    CloseBrace, // }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Keyword {
    If,
    Else,
    While,
    For,
    Return,
    Print,
    Fun,
    Var,
    Main,
}

pub fn tokenise(src: &str) -> Result<Vec<Token<'_>>, LexError<'_>> {
    let mut lexer = Lexer::new(src);
    let mut tokens = Vec::new();

    loop {
        let token = lexer.next_token()?;
        match token.kind {
            TokenKind::Eof => return Ok(tokens),
            _ => tokens.push(token),
        }
    }
}

impl<'src> Lexer<'src> {
    pub fn new(src: &'src str) -> Self {
        Self { src, position: 0 }
    }

    pub fn next_token(&mut self) -> Result<Token<'src>, LexError<'src>> {
        self.skip_whitespaces();
        let start = self.position;

        let Some(c) = self.src[start..].chars().next() else {
            return Ok(Spanned::new(TokenKind::Eof, Span::new(start, start)));
        };

        let next = self.src.as_bytes().get(start + 1).copied();
        let punct = match (c, next) {
            ('0'..='9', _) => return self.number(start),
            ('a'..='z' | 'A'..='Z', _) => return Ok(self.ident(start)),
            ('=', Some(b'=')) => Punct::EqEq,
            ('=', _) => Punct::Eq,
            ('>', Some(b'=')) => Punct::GtEq,
            ('>', _) => Punct::Gt,
            ('<', Some(b'=')) => Punct::LtEq,
            ('<', _) => Punct::Lt,
            ('+', Some(b'=')) => Punct::PlusEq,
            ('+', Some(b'+')) => Punct::PlusPlus,
            ('+', _) => Punct::Plus,
            ('-', Some(b'=')) => Punct::MinusEq,
            ('-', Some(b'-')) => Punct::MinusMinus,
            ('-', _) => Punct::Minus,
            ('*', Some(b'=')) => Punct::StarEq,
            ('*', _) => Punct::Star,
            ('/', Some(b'=')) => Punct::SlashEq,
            ('/', _) => Punct::Slash,
            ('%', _) => Punct::Percent,
            ('&', Some(b'&')) => Punct::AndAnd,
            ('|', Some(b'|')) => Punct::OrOr,
            ('!', Some(b'=')) => Punct::BangEq,
            ('!', _) => Punct::Bang,
            (';', _) => Punct::Semicolon,
            (',', _) => Punct::Comma,
            ('(', _) => Punct::OpenParen,
            (')', _) => Punct::CloseParen,
            ('{', _) => Punct::OpenBrace,
            ('}', _) => Punct::CloseBrace,
            _ => {
                let span = Span::new(start, start + c.len_utf8());
                return Err(Spanned::new(LexErrorKind::UnexpectedChar(c), span));
            },
        };

        self.position += punct.as_str().len();
        Ok(Spanned::new(TokenKind::Punct(punct), Span::new(start, self.position)))
    }

    fn number(&mut self, start: usize) -> Result<Token<'src>, LexError<'src>> {
        let span = self.alphanumeric(start);
        let slice = span.slice(self.src);

        if !slice.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Spanned::new(LexErrorKind::InvalidNumber(slice), span));
        }

        match slice.parse::<i64>() {
            Ok(value) => Ok(Spanned::new(TokenKind::Integer(value), span)),
            _ => Err(Spanned::new(LexErrorKind::InvalidInteger(slice), span)),
        }
    }

    fn ident(&mut self, start: usize) -> Token<'src> {
        let span = self.alphanumeric(start);
        let token = span.slice(self.src);

        let kind = match Keyword::from_str(token) {
            Ok(keyword) => TokenKind::Keyword(keyword),
            _ => TokenKind::Ident(token),
        };

        Spanned::new(kind, span)
    }

    fn alphanumeric(&mut self, start: usize) -> Span {
        let len = self.src[start..].bytes().take_while(u8::is_ascii_alphanumeric).count();
        self.position = start + len;
        Span::new(start, self.position)
    }

    fn skip_whitespaces(&mut self) {
        let len = self.src[self.position..].bytes().take_while(u8::is_ascii_whitespace).count();
        self.position += len;
    }
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        assert!(start <= end, "well, shit happens: {start} past its {end}");
        let start = u32::try_from(start).expect("source file to not be greater than u32::MAX");
        let end = u32::try_from(end).expect("source file to not be greater than u32::MAX");

        Self { start, end }
    }

    pub fn slice(self, src: &str) -> &str {
        &src[self.start as usize..self.end as usize]
    }

    pub fn merge(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

impl<K> Spanned<K> {
    pub fn new(kind: K, span: Span) -> Self {
        Self { kind, span }
    }

    pub fn map<U>(self, f: impl FnOnce(K) -> U) -> Spanned<U> {
        Spanned { kind: f(self.kind), span: self.span }
    }
}

impl Keyword {
    pub const fn as_str(&self) -> &str {
        match self {
            Self::If => "if",
            Self::Else => "else",
            Self::While => "while",
            Self::For => "for",
            Self::Return => "return",
            Self::Print => "print",
            Self::Fun => "fun",
            Self::Var => "var",
            Self::Main => "main",
        }
    }
}

impl Punct {
    pub const fn as_str(&self) -> &str {
        match self {
            Punct::Eq => "=",
            Punct::EqEq => "==",
            Punct::BangEq => "!=",
            Punct::LtEq => "<=",
            Punct::GtEq => ">=",
            Punct::PlusEq => "+=",
            Punct::MinusEq => "-=",
            Punct::StarEq => "*=",
            Punct::SlashEq => "/=",
            Punct::PlusPlus => "++",
            Punct::MinusMinus => "--",
            Punct::AndAnd => "&&",
            Punct::OrOr => "||",
            Punct::Bang => "!",
            Punct::Lt => "<",
            Punct::Gt => ">",
            Punct::Semicolon => ";",
            Punct::Comma => ",",
            Punct::Plus => "+",
            Punct::Minus => "-",
            Punct::Star => "*",
            Punct::Slash => "/",
            Punct::Percent => "%",
            Punct::OpenParen => "(",
            Punct::CloseParen => ")",
            Punct::OpenBrace => "{",
            Punct::CloseBrace => "}",
        }
    }
}

impl FromStr for Keyword {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s {
            "if" => Self::If,
            "else" => Self::Else,
            "while" => Self::While,
            "for" => Self::For,
            "return" => Self::Return,
            "print" => Self::Print,
            "fun" => Self::Fun,
            "var" => Self::Var,
            "main" => Self::Main,
            _ => return Err(()),
        })
    }
}

impl std::fmt::Display for Token<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use TokenKind::*;
        let position = self.span.start;

        match self.kind {
            Ident(ident) => write!(f, "<Ident, '{ident}', {position}>"),
            Integer(int) => write!(f, "<Integer, '{int}', {position}>"),
            Punct(punct) => write!(f, "<{punct:?}, '{}', {position}>", punct.as_str()),
            Eof => write!(f, "<Eof, {position}>"),
            Keyword(keyword) => write!(f, "<{keyword:?}, '{}', {position}>", keyword.as_str()),
        }
    }
}

impl std::fmt::Display for TokenKind<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ident(ident) => write!(f, "identifier: `{ident}`"),
            Self::Integer(int) => write!(f, "integer: `{int}`"),
            Self::Keyword(keyword) => write!(f, "keyword `{}`", keyword.as_str()),
            Self::Punct(punct) => write!(f, "`{}`", punct.as_str()),
            Self::Eof => f.write_str("end of input"),
        }
    }
}

impl std::fmt::Display for LexError<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let position = self.span.start;
        write!(f, "lexical error at {position}: {}", self.kind)
    }
}

impl std::fmt::Display for Span {
    // TODO: to use start..end in the future to show more instructive diagnostics
    // like rust error msgs :D
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.start)
    }
}

impl From<Punct> for TokenKind<'_> {
    fn from(value: Punct) -> Self {
        Self::Punct(value)
    }
}

impl From<i64> for TokenKind<'_> {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<Keyword> for TokenKind<'_> {
    fn from(value: Keyword) -> Self {
        Self::Keyword(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specficiation_example() {
        let tokens = tokenise("(33 + (912 * 11))").unwrap();
        let expected = [
            (Punct::OpenParen.into(), 0, 1),
            (33.into(), 1, 3),
            (Punct::Plus.into(), 4, 5),
            (Punct::OpenParen.into(), 6, 7),
            (912.into(), 7, 10),
            (Punct::Star.into(), 11, 12),
            (11.into(), 13, 15),
            (Punct::CloseParen.into(), 15, 16),
            (Punct::CloseParen.into(), 16, 17),
        ];

        assert_eq!(tokens.len(), expected.len());
        for (token, (kind, start, end)) in tokens.iter().zip(expected) {
            assert_eq!(token.kind, kind);
            assert_eq!(token.span, Span::new(start, end));
        }
    }

    #[test]
    fn display_follows_specification_format() {
        let output: Vec<_> =
            tokenise("(33 + (912 * 11))").unwrap().iter().map(ToString::to_string).collect();

        let expected = [
            r#"<OpenParen, '(', 0>"#,
            r#"<Integer, '33', 1>"#,
            r#"<Plus, '+', 4>"#,
            r#"<OpenParen, '(', 6>"#,
            r#"<Integer, '912', 7>"#,
            r#"<Star, '*', 11>"#,
            r#"<Integer, '11', 13>"#,
            r#"<CloseParen, ')', 15>"#,
            r#"<CloseParen, ')', 16>"#,
        ];

        assert_eq!(output, expected);
        println!("{output:#?}");
    }

    #[test]
    fn integer_past_i64_max_non_accepted() {
        let tokens = tokenise("(1 + 9223372036854775808)").unwrap_err();
        assert!(matches!(tokens.kind, LexErrorKind::InvalidInteger("9223372036854775808")));
        assert_eq!(tokens.span, Span::new(5, 24))
    }

    #[test]
    fn unexpected_char_is_rejected() {
        let tokens = tokenise("(1 + $)").unwrap_err();
        assert!(matches!(tokens.kind, LexErrorKind::UnexpectedChar('$')));
        assert_eq!(tokens.span, Span::new(5, 6))
    }

    #[test]
    fn declarations_are_tokenised() {
        let tokens = tokenise("Zx1 = 7;\n= Zx1").unwrap();
        let expected: [TokenKind; 6] = [
            TokenKind::Ident("Zx1"),
            Punct::Eq.into(),
            7.into(),
            Punct::Semicolon.into(),
            Punct::Eq.into(),
            TokenKind::Ident("Zx1"),
        ];

        assert_eq!(tokens.iter().map(|token| token.kind).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn function_tokens_are_tokenised() {
        let tokens = tokenise("fun f(a, b) var main").unwrap();
        let expected: [TokenKind; 9] = [
            Keyword::Fun.into(),
            TokenKind::Ident("f"),
            Punct::OpenParen.into(),
            TokenKind::Ident("a"),
            Punct::Comma.into(),
            TokenKind::Ident("b"),
            Punct::CloseParen.into(),
            Keyword::Var.into(),
            Keyword::Main.into(),
        ];

        assert_eq!(tokens.iter().map(|token| token.kind).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn sugar_tokens_are_tokenised() {
        let tokens = tokenise("for <= >= += -= *= /= ++ -- && || ! - < =").unwrap();
        let expected: [TokenKind; 15] = [
            Keyword::For.into(),
            Punct::LtEq.into(),
            Punct::GtEq.into(),
            Punct::PlusEq.into(),
            Punct::MinusEq.into(),
            Punct::StarEq.into(),
            Punct::SlashEq.into(),
            Punct::PlusPlus.into(),
            Punct::MinusMinus.into(),
            Punct::AndAnd.into(),
            Punct::OrOr.into(),
            Punct::Bang.into(),
            Punct::Minus.into(),
            Punct::Lt.into(),
            Punct::Eq.into(),
        ];

        assert_eq!(tokens.iter().map(|token| token.kind).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn print_remainder_and_not_equal_are_tokenised() {
        let tokens = tokenise("print % != ! =").unwrap();
        let expected: [TokenKind; 5] = [
            Keyword::Print.into(),
            Punct::Percent.into(),
            Punct::BangEq.into(),
            Punct::Bang.into(),
            Punct::Eq.into(),
        ];

        assert_eq!(tokens.iter().map(|token| token.kind).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn lone_ampersand_is_rejected() {
        let error = tokenise("a & b").unwrap_err();
        assert_eq!(error.kind, LexErrorKind::UnexpectedChar('&'));
    }

    #[test]
    fn number_followed_by_letters_is_rejected() {
        let error = tokenise("x = 237axy;").unwrap_err();
        assert_eq!(error.kind, LexErrorKind::InvalidNumber("237axy"));
        assert_eq!(error.span, Span::new(4, 10))
    }
}
