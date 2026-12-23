I want to create a task management application , which is a simple REST server, which manages task for
ai application development, there are two components
- A web/rest/graphql (network service) backend
- a cli which ai agent can use to create / update / list tasks for a project

the cli is modeled after bd beads but for MPV we can keep it simple, it should support following operations
- create a new project
- add a issues in a project, each issue has following information
    - id of the issue
    - issue tyeps  (task, bug, feature, epic , choe, docs, question, custom(string), etc ..)
    - description
    - tags (list of strings)
    - assignee (string)
    - priority  (int value) - 0-5
    - related issues
        - parent
        - blocked by etc ...
    - title
    - session logs
    - created at / updated at / closed at 
    - state (open / processing / review / done / closed)
    - commits (branch) (commit responsible in the git)
- list issue (filter)


cli interface
tl create "Improve performance of sql parser)
tl list
tl ready <- show next item to picl
tl claim <id>
tl remove-claim <id>
tl -state review <id> , etc ... 

come up with consistent scheme for the cli argument which is easy to remember

the backend authenticates with the API token, for MVP use hardcoded API , chooses during backend start

