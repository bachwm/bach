use serde::{Deserialize, Serialize};

use crate::line::{About, Said};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    Gpu(String),
    Cpu(String),
    CpuInstead(String),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Drawing {
    pub chosen: Chosen,
    pub by_the_cpu: usize,
}

impl Chosen {
    pub fn said(&self) -> String {
        self.told().line(About::Drawing, "").shown()
    }

    fn told(&self) -> Said {
        match self {
            Chosen::Gpu(name) => Said::well(format!("the GPU ({name})")),
            Chosen::Cpu(why) => Said::well(format!("the CPU; {why}")),
            Chosen::CpuInstead(why) => Said::degraded("the CPU; ", why),
        }
    }
}

impl Drawing {
    pub fn is_by_the_gpu(&self) -> bool {
        matches!(self.chosen, Chosen::Gpu(_))
    }

    pub(crate) fn said(&self, lit: usize) -> Said {
        let told = self.chosen.told();
        if !self.is_by_the_gpu() || self.by_the_cpu == 0 {
            return told;
        }
        let few = self.by_the_cpu;
        Said::degraded(
            format!("{}; ", self.chosen.said()),
            format!("{few} of {lit} lit screens are drawn by the CPU"),
        )
    }
}
