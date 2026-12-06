use super::json_property;

#[test]
fn the_json_property_of_a_mismatch_is_its_unescaped_keys() {
  assert_eq!(json_property("/"), Vec::<String>::new());
  assert_eq!(json_property("/dependencies"), vec!["dependencies"]);
  assert_eq!(json_property("/exports/.~1utils.js"), vec!["exports", "./utils.js"]);
}
