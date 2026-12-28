## ADDED Requirements

### Requirement: Blender cannot reach the agent
Blender started for a job SHALL NOT inherit any of the agent's handles, from v1 on. Where the sandbox is in use, it SHALL also block Blender from the PotFrame data folder and from the agent's socket or pipe.

#### Scenario: Scene tries the agent
- **WHEN** a job's scene, running in the sandbox, tries to open the agent's socket or pipe
- **THEN** the sandbox refuses it
