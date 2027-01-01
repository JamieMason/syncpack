use {
  crate::{
    source::{FormatMismatchVariant, Source},
    test::builder::TestBuilder,
  },
  serde_json::json,
};

/// Enough packages that they are checked on several threads
#[test]
fn mismatches_of_many_packages_are_attached_to_the_right_package_in_order() {
  const PACKAGES: usize = 300;
  let packages: Vec<serde_json::Value> = (0..PACKAGES)
    .map(|i| {
      let name = format!("pkg-{i}");
      let dependencies = if i.is_multiple_of(4) {
        json!({ "zebra": "1.0.0", "apple": "1.0.0" })
      } else {
        json!({ "apple": "1.0.0", "zebra": "1.0.0" })
      };
      if i.is_multiple_of(3) {
        json!({ "version": "0.0.0", "name": name, "dependencies": dependencies })
      } else {
        json!({ "name": name, "version": "0.0.0", "dependencies": dependencies })
      }
    })
    .collect();
  let ctx = TestBuilder::new().with_packages(packages).build_and_visit_formatting();

  let mut checked = 0;
  for source in &ctx.sources.all {
    let Source::Package {
      name,
      formatting_mismatches,
      ..
    } = source
    else {
      continue;
    };
    let Some(i) = name.strip_prefix("pkg-").and_then(|i| i.parse::<usize>().ok()) else {
      continue;
    };
    let mut expected: Vec<(&str, FormatMismatchVariant)> = vec![];
    if i.is_multiple_of(3) {
      expected.push(("/", FormatMismatchVariant::PackagePropertiesAreNotSorted));
    }
    if i.is_multiple_of(4) {
      expected.push(("/dependencies", FormatMismatchVariant::PropertyIsNotSortedAz));
    }
    let actual: Vec<(&str, FormatMismatchVariant)> = formatting_mismatches
      .iter()
      .map(|mismatch| (mismatch.property_path.as_str(), mismatch.variant.clone()))
      .collect();
    assert_eq!(actual, expected, "mismatches of {name}");
    if i.is_multiple_of(3) {
      let sorted_keys: Vec<&String> = formatting_mismatches[0].expected.as_object().expect("an object").keys().collect();
      assert_eq!(sorted_keys, ["name", "version", "dependencies"], "expected order of {name}");
      assert_eq!(
        formatting_mismatches[0].expected["name"],
        json!(name),
        "expected value belongs to {name}"
      );
    }
    checked += 1;
  }
  assert_eq!(checked, PACKAGES);
}

#[test]
fn sort_first_applies_when_sort_packages_is_off() {
  let ctx = TestBuilder::new()
    .with_config(json!({ "sortFirst": ["name", "version"], "sortPackages": false }))
    .with_package(json!({ "version": "0.0.0", "name": "pkg-a" }))
    .build_and_visit_formatting();
  let variants: Vec<FormatMismatchVariant> = ctx
    .sources
    .all
    .iter()
    .filter_map(|source| match source {
      Source::Package { formatting_mismatches, .. } => Some(formatting_mismatches.iter().map(|mismatch| mismatch.variant.clone())),
      _ => None,
    })
    .flatten()
    .collect();
  assert_eq!(variants, vec![FormatMismatchVariant::PackagePropertiesAreNotSorted]);
}

#[test]
fn unsorted_properties_and_unsorted_scripts_are_each_a_mismatch() {
  let ctx = TestBuilder::new()
    .with_package(json!({
      "version": "1.0.0",
      "name": "pkg-b",
      "scripts": { "test": "echo test", "build": "echo build" },
      "dependencies": { "foo": "2.0.0" }
    }))
    .build_and_visit_formatting();
  let mismatches = ctx
    .sources
    .all
    .iter()
    .find_map(|source| match source {
      Source::Package {
        name,
        formatting_mismatches,
        ..
      } if name == "pkg-b" => Some(formatting_mismatches),
      _ => None,
    })
    .expect("pkg-b exists");
  let actual: Vec<(&str, FormatMismatchVariant)> = mismatches
    .iter()
    .map(|mismatch| (mismatch.property_path.as_str(), mismatch.variant.clone()))
    .collect();
  assert_eq!(
    actual,
    vec![
      ("/", FormatMismatchVariant::PackagePropertiesAreNotSorted),
      ("/scripts", FormatMismatchVariant::PropertyIsNotSortedAz),
    ]
  );
}
