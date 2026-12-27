use anyhow::{anyhow, Result};
#[allow(unused_imports)]
use log::{debug, error, info, warn};
use std::collections::HashSet;

use crate::config::{AppConfig, TaskIssueProvider};

use crate::providers::common::model::IssueDetail;
use crate::providers::github::methods::{
    add_comment_to_github_issue, add_labels_to_github_issue, add_new_task_github,
    close_task_github, remove_labels_from_github_issue, view_issue_github,
};
use crate::providers::github::model::NewComment;
use crate::providers::gitlab::methods::{
    add_comment_to_gitlab_issue, add_labels_to_gitlab_issue, add_new_task_gitlab,
    close_task_gitlab, remove_labels_from_gitlab_issue, view_issue_gitlab,
};
use crate::providers::jira::methods::{
    add_comment_to_jira_issue, add_labels_to_jira_issue, add_new_task_jira, close_issue_jira,
    remove_labels_from_jira_issue, view_issue_jira,
};

const ERRMSG_DEFAULT_PROVIDER: &str =
    "No default provider was found. Set defaults.for_new_tasks to true for your chosen store.";

/// add a new task is either
/// add a new task to the default todo provider
/// or, a provider_id is supplied (gl3, o365_2)
/// and that is used to locate the correct provider.
pub async fn add_new_task(
    provider_id: &Option<String>,
    config: &AppConfig,
    title: &str,
    details: &str,
    tags: &Option<Vec<String>>,
) -> Result<(), anyhow::Error> {
    debug!("creating new task {} {:?}", &title, &tags);
    debug!("default provider is {:?}", &config.find_default_provider());

    let x = match provider_id {
        None => config
            .find_default_provider()?
            .ok_or_else(|| anyhow!(ERRMSG_DEFAULT_PROVIDER))?,
        Some(provider) => resolve_store(config, provider)?,
    };

    // Add the logic to call the appropriate add_new_task function based on the provider
    match x {
        TaskIssueProvider::GitHub(github_config, repo) => {
            add_new_task_github(&repo, &github_config, title, details, tags).await?
        }
        TaskIssueProvider::GitLab(gitlab_config, repo) => {
            add_new_task_gitlab(&repo, &gitlab_config, title, details, tags).await?
        }

        TaskIssueProvider::Jira(jira_config, project) => {
            add_new_task_jira(&project, &jira_config, title, details, tags).await?
        }
    }

    Ok(())
}

fn resolve_store(config: &AppConfig, id: &str) -> Result<TaskIssueProvider> {
    config.find_provider_by_id(id)?.ok_or_else(|| {
        anyhow!(
            "No issue store with id '{}'. Known stores: {:?}",
            id,
            config.provider_ids()
        )
    })
}

fn resolve_issue(config: &AppConfig, id: &str) -> Result<(TaskIssueProvider, String)> {
    let (store, issue) = id
        .split_once('/')
        .filter(|(store, issue)| !store.is_empty() && !issue.is_empty() && !issue.contains('/'))
        .ok_or_else(|| {
            anyhow!(
                "Issue id '{}' is invalid: expected <store_id>/<issue>, e.g. P/78. Known stores: {:?}",
                id,
                config.provider_ids()
            )
        })?;
    Ok((resolve_store(config, store)?, issue.to_owned()))
}

pub async fn remove_tags_from_task(
    app_config: &AppConfig,
    provider_and_issue: String,
    tags: &HashSet<String>,
) -> Result<(), anyhow::Error> {
    let (repository, issue_id) = resolve_issue(app_config, &provider_and_issue)?;

    match &repository {
        TaskIssueProvider::GitHub(github_config, repo_config) => {
            remove_labels_from_github_issue(repo_config, github_config, &issue_id, tags).await?
        }
        TaskIssueProvider::GitLab(gitlab_config, repo_config) => {
            remove_labels_from_gitlab_issue(repo_config, gitlab_config, &issue_id, tags).await?
        }
        TaskIssueProvider::Jira(jira_config, _) => {
            remove_labels_from_jira_issue(jira_config, &issue_id, tags).await?
        }
    }

    Ok(())
}

pub async fn add_tags_to_task(
    app_config: &AppConfig,
    provider_and_issue: String,
    tags: &HashSet<String>,
) -> Result<(), anyhow::Error> {
    let (repository, issue_id) = resolve_issue(app_config, &provider_and_issue)?;

    match &repository {
        TaskIssueProvider::GitHub(github_config, repo_config) => {
            add_labels_to_github_issue(repo_config, github_config, &issue_id, tags).await?
        }
        TaskIssueProvider::GitLab(gitlab_config, repo_config) => {
            add_labels_to_gitlab_issue(repo_config, gitlab_config, &issue_id, tags).await?
        }

        TaskIssueProvider::Jira(jira_config, _) => {
            add_labels_to_jira_issue(jira_config, &issue_id, tags).await?
        }
    }

    Ok(())
}

pub async fn close_task(app_config: &AppConfig, provider_and_issue: String) -> Result<()> {
    let (repository, issue_id) = resolve_issue(app_config, &provider_and_issue)?;

    match &repository {
        TaskIssueProvider::GitHub(github_config, repo_config) => {
            close_task_github(github_config, repo_config, &issue_id).await?
        }
        TaskIssueProvider::GitLab(gitlab_config, repo_config) => {
            close_task_gitlab(gitlab_config, repo_config, &issue_id).await?
        }
        TaskIssueProvider::Jira(jira_config, project_config) => {
            close_issue_jira(jira_config, project_config, &issue_id).await?
        }
    }

    Ok(())
}

pub async fn comment_task(
    app_config: &AppConfig,
    provider_and_issue: String,
    comment: String,
) -> Result<()> {
    let (repository, issue_id) = resolve_issue(app_config, &provider_and_issue)?;

    match &repository {
        TaskIssueProvider::GitHub(github_config, repo_config) => {
            add_comment_to_github_issue(
                repo_config,
                github_config,
                &issue_id,
                NewComment { body: comment },
            )
            .await?
        }
        TaskIssueProvider::GitLab(gitlab_config, repo_config) => {
            add_comment_to_gitlab_issue(repo_config, gitlab_config, &issue_id, comment.as_str())
                .await?
        }
        TaskIssueProvider::Jira(jira_config, _) => {
            add_comment_to_jira_issue(jira_config, &issue_id, comment.as_str()).await?
        }
    }

    Ok(())
}

/// Fetch the full detail (description, comments) of one issue, given its
/// `<store_id>/<issue>` id, from whichever provider owns it.
pub async fn view_task(app_config: &AppConfig, provider_and_issue: &str) -> Result<IssueDetail> {
    let (repository, issue_id) = resolve_issue(app_config, provider_and_issue)?;
    match &repository {
        TaskIssueProvider::GitHub(github_config, repo_config) => {
            view_issue_github(github_config, repo_config, &issue_id).await
        }
        TaskIssueProvider::GitLab(gitlab_config, repo_config) => {
            view_issue_gitlab(gitlab_config, repo_config, &issue_id).await
        }
        TaskIssueProvider::Jira(jira_config, project_config) => {
            view_issue_jira(jira_config, project_config, &issue_id).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> AppConfig {
        serde_yaml::from_str(
            r#"
colors: {tags: green, title: blue, issue_id: red}
labels: {priority_labels: []}
github.com:
  - repositories:
      - {id: P, color: blue, owner: example, repo: fixture}
"#,
        )
        .unwrap()
    }

    #[tokio::test]
    async fn unknown_store_reports_configured_ids() {
        let error = add_tags_to_task(&config(), "p/60".into(), &HashSet::new())
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("No issue store with id 'p'"));
        assert!(error.contains("Known stores: [\"P\"]"));
    }

    #[tokio::test]
    async fn new_task_requires_a_known_or_default_store() {
        let config = config();
        let error = add_new_task(&Some("p".into()), &config, "title", "", &None)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("No issue store with id 'p'"));

        let error = add_new_task(&None, &config, "title", "", &None)
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), ERRMSG_DEFAULT_PROVIDER);
    }

    #[test]
    fn validate_issue_id_before_dispatch() {
        let config = config();
        for invalid in ["60", "/60", "P/", "P/60/extra"] {
            let error = resolve_issue(&config, invalid).unwrap_err();
            assert!(error.to_string().contains("expected <store_id>/<issue>"));
        }
        let (_, issue) = resolve_issue(&config, "P/60").unwrap();
        assert_eq!(issue, "60");
    }
}
