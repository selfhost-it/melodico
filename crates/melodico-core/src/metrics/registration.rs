//! All metric registrations go through a domain. In tests keep the names
//! at registration time, before the encoder can omit empty families.
use prometheus_client::encoding::text::encode;
use prometheus_client::registry::{Metric, Registry, Unit};

#[derive(Default)]
pub(super) struct Domains {
    root: Registry,
    #[cfg(test)]
    pub(super) names: Vec<String>,
}

impl Domains {
    pub(super) fn domain(&mut self) -> Domain<'_> {
        Domain {
            registry: self.root.sub_registry_with_prefix("melodico"),
            #[cfg(test)]
            names: &mut self.names,
        }
    }

    pub(super) fn render(&self) -> String {
        let mut text = String::new();
        encode(&mut text, &self.root).expect("metrics encode into a String");
        text
    }
}

pub(super) struct Domain<'a> {
    registry: &'a mut Registry,
    #[cfg(test)]
    names: &'a mut Vec<String>,
}

impl Domain<'_> {
    pub(super) fn register(&mut self, name: &str, help: &str, metric: impl Metric) {
        #[cfg(test)]
        self.names.push(format!("melodico_{name}"));
        self.registry.register(name, help, metric);
    }

    pub(super) fn register_with_unit(
        &mut self,
        name: &str,
        help: &str,
        unit: Unit,
        metric: impl Metric,
    ) {
        #[cfg(test)]
        self.names
            .push(format!("melodico_{name}_{}", unit.as_str()));
        self.registry.register_with_unit(name, help, unit, metric);
    }
}
