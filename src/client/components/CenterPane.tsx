import { useReview } from '../context/ReviewContext';
import { DiffViewer } from './DiffViewer';
import { PRSummary } from './summary/PRSummary';

/** Content of the active view: the Summary by default, the diff under Changes. */
export function CenterPane() {
  const { centerView } = useReview();
  return <div className="h-full min-h-0">{centerView === 'summary' ? <PRSummary /> : <DiffViewer />}</div>;
}
