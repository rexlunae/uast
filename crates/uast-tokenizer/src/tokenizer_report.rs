//! The differences a comparison has found so far, listed up to a bound per kind.

use crate::tokenizer_agreement::LISTED;
use crate::tokenizer_difference_kind::DifferenceKind;
use crate::{TokenizerAgreement, TokenizerDifference};

#[derive(Default)]
pub(crate) struct Report {
    differences: Vec<TokenizerDifference>,
    listed: [usize; 5],
    unlisted: usize,
}

impl Report {
    pub(crate) fn push(&mut self, kind: DifferenceKind, difference: TokenizerDifference) {
        let listed = &mut self.listed[kind as usize];
        if *listed < LISTED {
            *listed += 1;
            self.differences.push(difference);
        } else {
            self.unlisted += 1;
        }
    }

    pub(crate) fn finish(self) -> TokenizerAgreement {
        TokenizerAgreement {
            differences: self.differences,
            unlisted: self.unlisted,
        }
    }
}
