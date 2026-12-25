## ADDED Requirements

### Requirement: A number is set with its suffix
Setting a number SHALL accept a suffixed literal where the site's type accepts that suffix and SHALL
write it as given. A suffix the type does not accept SHALL be refused.

#### Scenario: Set a percentage
- **WHEN** a host sets the number `60%` on a property written `50%`
- **THEN** the edit SHALL replace `50%` with `60%`
